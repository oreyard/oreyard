//! The window's frame: the server list on the left, and for the chosen server its header and
//! tabs, with the chosen tab below.

use std::time::Duration;

use gpui::{
    AnyElement, Context, ElementId, Entity, FocusHandle, FollowMode, FontWeight, KeyDownEvent,
    ListAlignment, ListState, SharedString, Subscription, Window, div, prelude::*, px,
};
use oreyard_core::FriendChange;
use oreyard_ui::{
    Avatar, Button, Icon, IconName, InputEvent, InputKey, Link, Tab, TextInput, Theme, dialog,
    fade, status_dot,
};

use crate::commands::{self, Suggestion};

use crate::servers::{ServerEntry, Servers, Status};
use crate::views::join_check::JoinCheck;
use crate::views::people::server_icon;
use crate::views::setup::{Setup, SetupEvent};
use crate::views::{
    backups, chat_page, console_page, delete_dialog, friends, home, oreyard_dialog, settings,
    status,
};

/// The tabs of a server.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Overview,
    Chat,
    Console,
    Friends,
    Backups,
    Settings,
}

impl Page {
    const ALL: [Page; 6] = [
        Page::Overview,
        Page::Chat,
        Page::Console,
        Page::Friends,
        Page::Backups,
        Page::Settings,
    ];

    fn label(self) -> &'static str {
        match self {
            Page::Overview => "Overview",
            Page::Chat => "Chat",
            Page::Console => "Console",
            Page::Friends => "Friends",
            Page::Backups => "Backups",
            Page::Settings => "Settings",
        }
    }

    /// What opening it is called in the anonymous numbers. Everyone sees the Overview.
    fn used(self) -> Option<&'static str> {
        match self {
            Page::Overview => None,
            Page::Chat => Some("chat"),
            Page::Console => Some("console"),
            Page::Friends => Some("friends"),
            Page::Backups => Some("backups"),
            Page::Settings => Some("settings"),
        }
    }
}

/// A question waiting for an answer, asked right where the action was.
#[derive(Clone, PartialEq, Eq)]
pub enum Confirm {
    /// Put this backup back?
    Restore(String),
    /// Delete the server? `everything`: its backups too.
    Delete { everything: bool },
    /// Disconnect Oreyard from playit.gg?
    Unlink,
}

pub struct Shell {
    pub(crate) servers: Entity<Servers>,
    /// The server chosen in the sidebar, by name.
    selected: Option<String>,
    pub(crate) page: Page,
    /// The Console tab's command box. One for the window; it types into the chosen server.
    pub(crate) command: Entity<TextInput>,
    /// The Chat tab's message box, its list of messages, and what that list is showing.
    pub(crate) chat: Entity<TextInput>,
    pub(crate) chat_list: ListState,
    pub(crate) chat_shown: Option<chat_page::Shown>,
    /// The Friends tab's name box.
    pub(crate) friend_name: Entity<TextInput>,
    /// The friend whose profile is open there.
    pub(crate) friend: Option<String>,
    /// "Friend can't join?" is open there.
    pub(crate) join_check: Option<JoinCheck>,
    /// The Settings tab's box for the message under the server's name.
    pub(crate) motd: Entity<TextInput>,
    /// Which server's message is in the box, so switching servers loads the right one.
    motd_for: Option<String>,
    /// "Copied" shows on the Copy button for a moment after copying.
    pub(crate) copied: bool,
    pub(crate) confirm: Option<Confirm>,
    /// The part of the Settings tab that's open.
    pub(crate) section: settings::Section,
    /// The first-run screens (or making another server), covering the window while open.
    setup: Option<(Entity<Setup>, Subscription)>,
    /// Numbers Home reads from files, kept for a moment (see `home::Facts`).
    pub(crate) facts: Option<home::Facts>,
    /// The command box's suggestions: the one picked (↑ ↓), and the text it was picked for.
    pub(crate) pick: usize,
    pick_for: String,
    /// ↑ or ↓ moved the pick, so Enter takes the suggestion instead of sending.
    picked_by_keys: bool,
    /// Escape hid the suggestions while the box holds this text.
    hidden_for: Option<String>,
    /// Commands sent, oldest first, for ↑ and ↓ in an empty box; and where ↑ ↓ are in it.
    history: Vec<String>,
    history_at: Option<usize>,
    /// The window's close button was pressed while a server runs: ask what to do.
    closing: bool,
    /// The settings for Oreyard itself are open.
    pub(crate) oreyard_open: bool,
    /// Holds the keyboard while a question is open over the page, for Enter and Escape.
    pub(crate) dialog_focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl Shell {
    pub fn new(servers: Entity<Servers>, window: &mut Window, cx: &mut Context<Shell>) -> Shell {
        let command = cx.new(|cx| TextInput::new("Type a command", cx));
        let chat = cx.new(|cx| TextInput::new("Message everyone", cx));
        let friend_name = cx.new(|cx| TextInput::new("Minecraft name", cx));
        let motd = cx.new(|cx| TextInput::new("Come build with us!", cx));
        let subscriptions = vec![
            // Redraw whenever the servers change.
            cx.observe(&servers, |_shell, _servers, cx| cx.notify()),
            // When the window comes to the front, read the list again: a server may have been
            // made or started from a terminal meanwhile.
            cx.observe_window_activation(window, |shell, window, cx| {
                if window.is_window_active() {
                    shell.servers.update(cx, |servers, cx| servers.refresh(cx));
                }
            }),
            // Enter in the command box sends the command to the chosen server.
            cx.subscribe(&command, |shell, _input, event: &InputEvent, cx| {
                shell.command_event(event, cx);
            }),
            cx.subscribe(&chat, |shell, input, event: &InputEvent, cx| {
                let InputEvent::Submit(text) = event else {
                    return;
                };
                // Enter empties the box; put the message back if it couldn't go.
                if !shell.send_chat_text(text, cx) {
                    input.update(cx, |input, cx| input.set_text(text.clone(), cx));
                }
            }),
            cx.subscribe(&friend_name, |shell, input, event: &InputEvent, cx| {
                let InputEvent::Submit(text) = event else {
                    return;
                };
                // Enter empties the box; the name only comes back if it was refused (a typo
                // is then fixed, not typed again).
                if !shell.add_friend(text, cx) {
                    input.update(cx, |input, cx| input.set_text(text.clone(), cx));
                }
            }),
            cx.subscribe(&motd, |shell, _input, event: &InputEvent, cx| {
                let InputEvent::Submit(text) = event else {
                    return;
                };
                shell.set_property("motd", text, cx);
                // Enter empties the box (right for commands); put the saved message back.
                shell.motd_for = None;
            }),
        ];
        // Measure the PC and the servers every few seconds, for the System card. Redrawing
        // with each reading also keeps "On for 2 h 14 min" and "Playing now · 48 min" ticking.
        cx.spawn(async move |shell, cx| {
            loop {
                cx.background_executor()
                    .timer(crate::servers::SAMPLE_EVERY)
                    .await;
                let alive = shell.update(cx, |shell, cx| {
                    shell.servers.update(cx, |servers, cx| servers.sample(cx));
                    cx.notify();
                });
                if alive.is_err() {
                    return;
                }
            }
        })
        .detach();
        let mut shell = Shell {
            servers,
            selected: None,
            page: Page::Overview,
            command,
            chat,
            chat_list: {
                // Like a messenger: starts at the newest, and follows new ones while at the
                // bottom.
                let list = ListState::new(0, ListAlignment::Bottom, px(400.));
                list.set_follow_mode(FollowMode::Tail);
                list
            },
            chat_shown: None,
            friend_name,
            friend: None,
            join_check: None,
            motd,
            motd_for: None,
            copied: false,
            pick: 0,
            pick_for: String::new(),
            picked_by_keys: false,
            hidden_for: None,
            history: Vec::new(),
            history_at: None,
            confirm: None,
            section: settings::Section::Look,
            setup: None,
            facts: None,
            closing: false,
            oreyard_open: false,
            dialog_focus: cx.focus_handle(),
            _subscriptions: subscriptions,
        };
        // The close button: with a server running, ask first (see `should_close`).
        let this = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            this.update(cx, |shell, cx| shell.should_close(window, cx))
                .unwrap_or(true)
        });
        // The first run: Oreyard doesn't know who you are yet.
        let first_run = shell
            .servers
            .read(cx)
            .oreyard()
            .is_some_and(|oreyard| oreyard.player_name().is_none());
        if first_run {
            shell.open_setup(true, window, cx);
        }
        shell.dev_start(cx);
        shell
    }

    /// Shows a server on one of its tabs (a click on a notification or in the tray).
    pub fn open(&mut self, name: String, page: Page, cx: &mut Context<Shell>) {
        if self.setup.is_none() {
            self.selected = Some(name);
            self.page = page;
            self.confirm = None;
            // On the Friends page: whoever just tried to join, not who was picked before.
            self.friend = None;
            self.join_check = None;
            cx.notify();
        }
    }

    /// Can the window close? Not while a server runs: closing would leave it with no window,
    /// so the person chooses between stopping it and keeping it running in the tray.
    fn should_close(&mut self, window: &mut Window, cx: &mut Context<Shell>) -> bool {
        let servers = self.servers.read(cx);
        let on = servers.entries.iter().any(ServerEntry::is_ours);
        if servers.quitting || !on {
            return true;
        }
        self.closing = true;
        window.focus(&self.dialog_focus, cx);
        cx.notify();
        false
    }

    /// The question when closing the window while a server runs.
    fn closing_question(&self, theme: &Theme, cx: &mut Context<Shell>) -> impl IntoElement {
        let servers = self.servers.read(cx);
        let on: Vec<&ServerEntry> = servers
            .entries
            .iter()
            .filter(|entry| entry.is_ours())
            .collect();
        let title = match on.as_slice() {
            [entry] => format!("{} is still on", entry.server.title()),
            _ => format!("{} servers are still on", on.len()),
        };
        let playing: usize = on.iter().map(|entry| entry.activity.online().len()).sum();
        let playing = match playing {
            0 => None,
            1 => Some("1 friend is playing.".to_string()),
            n => Some(format!("{n} friends are playing.")),
        };
        let has_tray = cx.global::<crate::HasTray>().0;
        let stop = |shell: &mut Shell, cx: &mut Context<Shell>| {
            shell.closing = false;
            crate::quit(cx);
        };
        let cancel = |shell: &mut Shell, cx: &mut Context<Shell>| {
            shell.closing = false;
            cx.notify();
        };
        let body = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .children(playing.map(|text| div().text_sm().text_color(theme.text_muted).child(text)))
            .child(
                div()
                    .mt_4()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        Button::new("close-stop", "Stop and quit")
                            .primary()
                            .on_click(cx.listener(move |shell, _e, _w, cx| stop(shell, cx))),
                    )
                    .when(has_tray, |buttons| {
                        buttons.child(
                            Button::new("close-keep", "Keep running in the tray").on_click(
                                cx.listener(|shell, _e, window, cx| {
                                    shell.closing = false;
                                    window.remove_window();
                                    cx.notify();
                                }),
                            ),
                        )
                    })
                    .child(
                        div().flex().justify_center().pt_1().child(
                            Link::new("close-cancel", "Cancel")
                                .on_click(cx.listener(move |shell, _e, _w, cx| cancel(shell, cx))),
                        ),
                    ),
            );
        dialog(420., body, cx)
            .track_focus(&self.dialog_focus)
            .on_key_down(
                cx.listener(move |shell, event: &KeyDownEvent, _window, cx| {
                    match event.keystroke.key.as_str() {
                        "enter" => stop(shell, cx),
                        "escape" => cancel(shell, cx),
                        _ => {}
                    }
                }),
            )
    }

    /// Opens the setup: at Welcome (`welcome`), or at "Make your world" for another server.
    pub(crate) fn open_setup(
        &mut self,
        welcome: bool,
        window: &mut Window,
        cx: &mut Context<Shell>,
    ) {
        let servers = self.servers.clone();
        let setup = cx.new(|cx| Setup::new(servers, welcome, window, cx));
        let subscription = cx.subscribe(&setup, |shell, _setup, event: &SetupEvent, cx| {
            let SetupEvent::Done(server) = event;
            if let Some(name) = server {
                shell.selected = Some(name.clone());
                shell.page = Page::Overview;
            }
            shell.setup = None;
            cx.notify();
        });
        self.setup = Some((setup, subscription));
        cx.notify();
    }

    /// For developing only (debug builds): `OREYARD_DEV_START=<server>` starts that server,
    /// `OREYARD_DEV_SELECT=<server>` picks one, and `OREYARD_DEV_PAGE=<tab>` opens a tab, so
    /// screens can be checked without clicking. Release builds leave this out entirely.
    #[cfg(debug_assertions)]
    fn dev_start(&mut self, cx: &mut Context<Shell>) {
        if let Ok(name) = std::env::var("OREYARD_DEV_START") {
            self.selected = Some(name.clone());
            self.servers
                .update(cx, |servers, cx| servers.start(&name, cx));
        }
        if let Ok(page) = std::env::var("OREYARD_DEV_PAGE")
            && let Some(page) = Page::ALL
                .into_iter()
                .find(|p| p.label().eq_ignore_ascii_case(&page))
        {
            self.page = page;
        }
        self.oreyard_open = std::env::var_os("OREYARD_DEV_OREYARD").is_some();
        if std::env::var_os("OREYARD_DEV_JOIN_CHECK").is_some() {
            self.join_check = Some(JoinCheck::new());
        }
        if let Ok(name) = std::env::var("OREYARD_DEV_SELECT") {
            self.selected = Some(name);
        }
    }

    #[cfg(not(debug_assertions))]
    fn dev_start(&mut self, _cx: &mut Context<Shell>) {}

    /// The chosen server's name; the first server if none was chosen (or it's gone).
    pub(crate) fn selected_name(&self, cx: &gpui::App) -> Option<String> {
        let servers = self.servers.read(cx);
        self.selected
            .as_ref()
            .filter(|name| servers.entry(name).is_some())
            .cloned()
            .or_else(|| servers.entries.first().map(|e| e.server.name.clone()))
    }

    /// The suggestions for what's in the command box (none after Escape, until it changes).
    pub(crate) fn suggestions(&mut self, cx: &mut Context<Shell>) -> Vec<Suggestion> {
        let text = self.command.read(cx).text().to_string();
        if self.pick_for != text {
            self.pick_for = text.clone();
            self.pick = 0;
            self.picked_by_keys = false;
            // Typing over a command from before leaves the history.
            if self
                .history_at
                .is_some_and(|at| self.history.get(at) != Some(&text))
            {
                self.history_at = None;
            }
        }
        if self.hidden_for.as_deref() == Some(text.as_str()) {
            return Vec::new();
        }
        let players = self
            .selected_name(cx)
            .map(|name| self.players(&name, cx))
            .unwrap_or_default();
        let suggestions = commands::suggest(&text, &players);
        self.pick = self.pick.min(suggestions.len().saturating_sub(1));
        suggestions
    }

    /// Names to suggest in commands: who's on first, then the friends list.
    fn players(&self, name: &str, cx: &gpui::App) -> Vec<String> {
        let servers = self.servers.read(cx);
        let Some(entry) = servers.entry(name) else {
            return Vec::new();
        };
        let mut players: Vec<String> = Vec::new();
        let online = entry
            .activity
            .online()
            .into_iter()
            .map(|(player, _)| player);
        let friends = entry.friends.iter().map(|friend| friend.name.clone());
        for player in online
            .chain(friends)
            .chain(servers.owner().map(str::to_string))
        {
            if !players.iter().any(|p| p.eq_ignore_ascii_case(&player)) {
                players.push(player);
            }
        }
        players
    }

    /// Puts a suggestion in the command box.
    pub(crate) fn take_suggestion(&mut self, suggestion: &Suggestion, cx: &mut Context<Shell>) {
        let fill = suggestion.fill.clone();
        self.command
            .update(cx, |input, cx| input.set_text(fill, cx));
        cx.notify();
    }

    /// Keys in the command box: Enter sends; Tab completes; ↑ ↓ pick a suggestion, or go
    /// through the commands sent before; Escape hides the suggestions.
    fn command_event(&mut self, event: &InputEvent, cx: &mut Context<Shell>) {
        let key = match event {
            InputEvent::Submit(text) => {
                // A suggestion picked with ↑ ↓: Enter takes it (the box emptied itself).
                if self.picked_by_keys && self.pick_for == *text {
                    self.command
                        .update(cx, |input, cx| input.set_text(text.clone(), cx));
                    let suggestions = self.suggestions(cx);
                    if let Some(suggestion) = suggestions.get(self.pick) {
                        self.take_suggestion(suggestion, cx);
                    }
                    return;
                }
                let text = text.trim().to_string();
                if !text.is_empty() && self.history.last() != Some(&text) {
                    self.history.push(text.clone());
                }
                self.history_at = None;
                self.send(&text, cx);
                return;
            }
            InputEvent::Key(key) => *key,
        };
        let suggestions = self.suggestions(cx);
        let can_pick = suggestions.iter().any(|s| s.fills(&self.pick_for));
        match key {
            InputKey::Tab => {
                if let Some(suggestion) = suggestions.get(self.pick) {
                    self.take_suggestion(suggestion, cx);
                }
            }
            InputKey::Up | InputKey::Down if can_pick && self.history_at.is_none() => {
                let count = suggestions.len();
                self.pick = match key {
                    InputKey::Up => (self.pick + count - 1) % count,
                    _ => (self.pick + 1) % count,
                };
                self.picked_by_keys = true;
            }
            InputKey::Up => {
                if self.history.is_empty()
                    || (self.history_at.is_none() && !self.pick_for.is_empty())
                {
                    return;
                }
                let at = self
                    .history_at
                    .map_or(self.history.len() - 1, |at| at.saturating_sub(1));
                self.recall(Some(at), cx);
            }
            InputKey::Down => {
                let Some(at) = self.history_at else {
                    return;
                };
                self.recall((at + 1 < self.history.len()).then_some(at + 1), cx);
            }
            InputKey::Escape => self.hidden_for = Some(self.pick_for.clone()),
        }
        cx.notify();
    }

    /// Puts a command sent before back in the box (`None`: past the newest, an empty box).
    fn recall(&mut self, at: Option<usize>, cx: &mut Context<Shell>) {
        self.history_at = at;
        let text = at
            .and_then(|at| self.history.get(at).cloned())
            .unwrap_or_default();
        // A command from before is complete; suggestions would only cover it.
        self.hidden_for = Some(text.clone());
        self.command
            .update(cx, |input, cx| input.set_text(text, cx));
    }

    pub(crate) fn send(&mut self, command: &str, cx: &mut Context<Shell>) {
        if let Some(name) = self.selected_name(cx) {
            self.servers
                .update(cx, |servers, cx| servers.send(&name, command, cx));
        }
    }

    pub(crate) fn show(&mut self, page: Page, cx: &mut Context<Shell>) {
        self.page = page;
        if let Some(part) = page.used() {
            self.servers.read(cx).used(part);
        }
        self.confirm = None;
        cx.notify();
    }

    /// The Send button: sends what's in the chat box, or leaves it there if it can't go.
    pub(crate) fn send_chat(&mut self, cx: &mut Context<Shell>) {
        let text = self.chat.update(cx, |input, cx| input.take(cx));
        if !self.send_chat_text(&text, cx) {
            self.chat.update(cx, |input, cx| input.set_text(text, cx));
        }
    }

    fn send_chat_text(&mut self, text: &str, cx: &mut Context<Shell>) -> bool {
        let Some(name) = self.selected_name(cx) else {
            return false;
        };
        self.servers
            .update(cx, |servers, cx| servers.send_chat(&name, text, cx))
    }

    /// Gives back whether the friend is being added (`false`: refused, with a message why).
    pub(crate) fn add_friend(&mut self, player: &str, cx: &mut Context<Shell>) -> bool {
        let player = player.trim().to_string();
        let Some(name) = self.selected_name(cx) else {
            return false;
        };
        if player.is_empty() {
            return true;
        }
        self.servers.update(cx, |servers, cx| {
            servers.change_friends(&name, FriendChange::Add(player), cx)
        })
    }

    pub(crate) fn set_property(&mut self, key: &str, value: &str, cx: &mut Context<Shell>) {
        if let Some(name) = self.selected_name(cx) {
            self.servers.update(cx, |servers, cx| {
                servers.set_property(&name, key, value, cx)
            });
        }
    }

    /// "Change icon": the system's file picker, then that picture becomes the icon.
    pub(crate) fn pick_icon(&mut self, cx: &mut Context<Shell>) {
        let Some(name) = self.selected_name(cx) else {
            return;
        };
        let picked = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Use as icon".into()),
        });
        cx.spawn(async move |shell, cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            let Some(picture) = paths.into_iter().next() else {
                return;
            };
            let _ = shell.update(cx, |shell, cx| {
                shell
                    .servers
                    .update(cx, |servers, cx| servers.set_icon(&name, picture, cx));
            });
        })
        .detach();
    }

    pub(crate) fn set_backup_rules(
        &mut self,
        rules: oreyard_core::BackupRules,
        cx: &mut Context<Shell>,
    ) {
        if let Some(name) = self.selected_name(cx) {
            self.servers
                .update(cx, |servers, cx| servers.set_backup_rules(&name, rules, cx));
        }
    }

    pub(crate) fn set_memory(&mut self, memory_mb: u32, cx: &mut Context<Shell>) {
        if let Some(name) = self.selected_name(cx) {
            self.servers
                .update(cx, |servers, cx| servers.set_memory(&name, memory_mb, cx));
        }
    }

    /// Puts a server's message into the message box, once each time another server is shown,
    /// so what someone is typing isn't overwritten on every redraw.
    pub(crate) fn load_motd(&mut self, name: &str, motd: &str, cx: &mut Context<Shell>) {
        if self.motd_for.as_deref() != Some(name) {
            self.motd_for = Some(name.to_string());
            self.motd
                .update(cx, |input, cx| input.set_text(motd.to_string(), cx));
        }
    }

    /// Copies text and shows "Copied" on the button for two seconds.
    pub(crate) fn copy(&mut self, text: String, cx: &mut Context<Shell>) {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
        self.servers.read(cx).used("copy_address");
        self.copied = true;
        cx.notify();
        cx.spawn(async move |shell, cx| {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            let _ = shell.update(cx, |shell, cx| {
                shell.copied = false;
                cx.notify();
            });
        })
        .detach();
    }

    fn sidebar(&self, selected: Option<&str>, cx: &mut Context<Shell>) -> impl IntoElement + use<> {
        let theme = Theme::of(cx).clone();
        let servers = self.servers.read(cx);
        let owner = servers.owner().map(str::to_string);
        let newer = servers.newer.clone();
        let items: Vec<AnyElement> = servers
            .entries
            .iter()
            .map(|entry| {
                let name = entry.server.name.clone();
                let is_selected = selected == Some(name.as_str());
                let (word, color) = status::entry_label(entry, &theme);
                let running = color == theme.success || color == theme.busy;
                // The status sits on the icon's corner: green, yellow or red; none when off.
                let badge = (running || color == theme.danger).then(|| {
                    let state = format!("side-badge-{name}-{word}");
                    fade(
                        state,
                        div()
                            .absolute()
                            .right(px(-3.))
                            .bottom(px(-3.))
                            .size(px(12.))
                            .rounded_full()
                            .border_2()
                            .border_color(if is_selected {
                                theme.surface
                            } else {
                                theme.sidebar
                            })
                            .bg(color),
                    )
                });
                // The dot on the icon tells the state; words only when friends are on, which is
                // worth a look. (A "Starting" here squeezed the name, then let it go again.)
                let on = entry.activity.online().len();
                let friends_on = (on > 0).then(|| format!("{on} on"));
                div()
                    .id(ElementId::Name(SharedString::from(format!("side-{name}"))))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px_2()
                    .py(px(7.))
                    .rounded(theme.radius_small)
                    .text_sm()
                    .cursor_pointer()
                    .when(is_selected, |item| {
                        item.bg(theme.surface).font_weight(FontWeight::SEMIBOLD)
                    })
                    .when(!is_selected, |item| {
                        item.hover(|style| style.bg(theme.background))
                    })
                    .child(
                        div()
                            .relative()
                            .flex_none()
                            .child(server_icon(entry, 28., px(6.), &theme))
                            .children(badge),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(entry.server.title().to_string()),
                    )
                    .children(friends_on.map(|friends_on| {
                        fade(
                            format!("side-on-{name}"),
                            div()
                                .text_xs()
                                .text_color(theme.text_muted)
                                .child(friends_on),
                        )
                    }))
                    .on_click(cx.listener(move |shell, _event, _window, cx| {
                        shell.selected = Some(name.clone());
                        shell.confirm = None;
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();

        div()
            .w(px(232.))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .gap_1()
            .px_3()
            .py_5()
            .bg(theme.sidebar)
            .border_r_1()
            .border_color(theme.surface)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px_3()
                    .pb_5()
                    .child(logo(&theme))
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::BOLD)
                            .child("Oreyard"),
                    ),
            )
            .child(
                div()
                    .px_3()
                    .pb(px(6.))
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text_muted)
                    .child("YOUR SERVERS"),
            )
            .children(items)
            .child(
                Link::new("new-server", "New server")
                    .icon(IconName::Plus)
                    .mt_1()
                    .px_3()
                    .py(px(10.))
                    .on_click(
                        cx.listener(|shell, _event, window, cx| {
                            shell.open_setup(false, window, cx)
                        }),
                    ),
            )
            .child(div().flex_1())
            .children(newer.map(|newer| {
                fade(
                    format!("update-{}", newer.version),
                    div().child(
                        Link::new("update", format!("Update to {}", newer.version))
                            .icon(IconName::Download)
                            .px_3()
                            .py(px(10.))
                            .on_click(move |_event, _window, cx| {
                                cx.open_url(&crate::updates::page(&newer));
                            }),
                    ),
                )
            }))
            // You, at the bottom: click for your name and Oreyard's own settings.
            .children(owner.map(|owner| {
                div()
                    .id("owner")
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px_3()
                    .py(px(8.))
                    .rounded(theme.radius_small)
                    .text_size(px(13.))
                    .text_color(theme.text_muted)
                    .cursor_pointer()
                    .hover(|style| style.bg(theme.background))
                    .child(Avatar::new(&owner, 28.))
                    .child(div().min_w_0().truncate().child(owner))
                    .on_click(cx.listener(|shell, _event, window, cx| {
                        shell.oreyard_open = true;
                        window.focus(&shell.dialog_focus, cx);
                        cx.notify();
                    }))
            }))
    }

    fn header(&self, entry: &ServerEntry, cx: &Context<Shell>) -> impl IntoElement + use<> {
        let theme = Theme::of(cx).clone();
        let config = &entry.server.config;
        let name = entry.server.name.clone();
        let (word, color) = status::entry_label(entry, &theme);
        let servers = self.servers.clone();

        // While it runs: where friends join, with a button to copy it. When it's off: one
        // big Start, the only thing to do.
        let state = self.servers.read(cx);
        let internet = &state.internet;
        let invite = entry.is_running().then(|| {
            let address = state.address_for_friends(entry);
            let to_copy = address.clone();
            let anywhere = state.internet_address(entry).is_some();
            div()
                .flex()
                .items_center()
                .gap_2()
                .p_1()
                .pl(px(14.))
                .rounded(px(10.))
                .border_1()
                .border_color(theme.border)
                .bg(theme.surface)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .text_xs()
                        .text_color(theme.text_muted)
                        // The globe: this address works from any network, not just this Wi-Fi.
                        .when(anywhere, |label| {
                            label.child(
                                Icon::new(IconName::Globe)
                                    .size(px(13.))
                                    .color(theme.success),
                            )
                        })
                        .child("Join at"),
                )
                .child(fade(
                    format!("address-{address}"),
                    div()
                        .font_family(theme.mono_font.clone())
                        .text_size(px(15.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(address.clone()),
                ))
                .child(
                    Button::new("copy-address", if self.copied { "Copied" } else { "Copy" })
                        .primary()
                        .small()
                        .icon(if self.copied {
                            IconName::Check
                        } else {
                            IconName::Copy
                        })
                        .on_click(cx.listener(move |shell, _event, _window, cx| {
                            shell.copy(to_copy.clone(), cx)
                        })),
                )
        });
        // Not set up for friends elsewhere yet: one button does it (approved on playit.gg).
        let from_anywhere = (entry.is_ours() && !internet.linked).then(|| {
            let servers = self.servers.clone();
            let name = name.clone();
            match internet.linking.clone() {
                Some((url, _)) => div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        Button::new("approve-playit", "Approve on playit.gg")
                            .small()
                            .icon(IconName::Globe)
                            .on_click(move |_event, _window, cx| cx.open_url(&url)),
                    )
                    .child(
                        Link::new("cancel-playit", "Cancel")
                            .small()
                            .quiet()
                            .on_click(move |_event, _window, cx| {
                                servers.update(cx, |servers, cx| servers.cancel_link(cx))
                            }),
                    )
                    .into_any_element(),
                None => Button::new("from-anywhere", "From anywhere")
                    .small()
                    .icon(IconName::Globe)
                    .on_click(move |_event, _window, cx| {
                        let url = servers.update(cx, |servers, cx| servers.link_playit(&name, cx));
                        if let Some(url) = url {
                            cx.open_url(&url);
                        }
                    })
                    .into_any_element(),
            }
        });
        let button = if entry.can_stop() {
            Button::new("stop", "Stop")
                .icon(IconName::Stop)
                .on_click(move |_event, _window, cx| servers.update(cx, |s, cx| s.stop(&name, cx)))
                .into_any_element()
        } else if entry.can_start() {
            Button::new("start", "Start")
                .primary()
                .large()
                .icon(IconName::Play)
                .on_click(move |_event, _window, cx| servers.update(cx, |s, cx| s.start(&name, cx)))
                .into_any_element()
        } else {
            let busy = if entry.is_ours() { "Stop" } else { "Start" };
            Button::new("busy", busy).disabled(true).into_any_element()
        };

        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_4()
            .child(
                div()
                    .size(px(56.))
                    .flex_none()
                    .rounded(theme.radius)
                    .border_1()
                    .border_color(theme.border)
                    .overflow_hidden()
                    .child(server_icon(entry, 54., px(11.), &theme)),
            )
            .child(
                div()
                    .flex_grow(1.)
                    .flex_shrink(1.)
                    .flex_basis(px(240.))
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_2xl()
                            .font_weight(FontWeight::BOLD)
                            .truncate()
                            .child(entry.server.title().to_string()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_sm()
                            .text_color(theme.text_muted)
                            .child(status_dot(color))
                            .child(fade(
                                format!("status-{word}"),
                                div()
                                    .flex_none()
                                    .text_color(color)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(word),
                            ))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .child(format!("·  Minecraft {}", config.version)),
                            ),
                    ),
            )
            // The address and the buttons move under the name together, and take a second row
            // themselves in a small window. Start turning into the address and Stop fades,
            // rather than jumping.
            .child(fade(
                format!("actions-{}", entry.is_running()),
                div()
                    .max_w_full()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_3()
                    .children(invite)
                    .children(from_anywhere)
                    .child(button),
            ))
    }
}

/// The Oreyard logo, next to the name in the sidebar.
pub fn logo(_theme: &Theme) -> impl IntoElement + use<> {
    crate::logo::mark(26.)
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Shell>) -> impl IntoElement {
        let theme = Theme::of(cx).clone();
        let closing = self
            .closing
            .then(|| self.closing_question(&theme, cx).into_any_element());
        if let Some((setup, _)) = &self.setup {
            return div()
                .relative()
                .size_full()
                .child(setup.clone())
                .children(closing);
        }
        let deleting = match self.confirm {
            Some(Confirm::Delete { everything }) => delete_dialog::render(self, everything, cx),
            _ => None,
        };
        let oreyard = self.oreyard_open.then(|| oreyard_dialog::render(self, cx));
        let narrow = window.viewport_size().width < px(1000.);
        let selected = self.selected_name(cx);
        let sidebar = self.sidebar(selected.as_deref(), cx);

        let servers = self.servers.read(cx);
        let quitting = servers.quitting;
        let error = servers.error.clone();
        let main: AnyElement = match selected.as_deref().and_then(|name| servers.entry(name)) {
            Some(entry) => {
                let header = self.header(entry, cx).into_any_element();
                // Only for states that last (a crash, a server started from a terminal). Getting
                // ready to start takes a moment: a bar for it pushed the page down and back up,
                // so its steps show in the Performance tile instead.
                let preparing = matches!(entry.status, Status::Preparing(_));
                let detail = status::detail(&entry.status)
                    .filter(|_| !preparing)
                    .map(|text| {
                        let border = if status::is_problem(&entry.status) {
                            theme.danger
                        } else {
                            theme.border
                        };
                        div()
                            .px_4()
                            .py_3()
                            .rounded(theme.radius_small)
                            .border_1()
                            .border_color(border)
                            .text_sm()
                            .child(text)
                    });
                // Messages ("Riya can join now.") float over the bottom of the page instead
                // of pushing it down: nothing moves under the pointer when they come and go.
                let message = entry.message.clone().map(|message| {
                    let color = if message.good {
                        theme.success
                    } else {
                        theme.danger
                    };
                    div()
                        .absolute()
                        .bottom_4()
                        .left_0()
                        .right_0()
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .max_w(px(560.))
                                .px_4()
                                .py_3()
                                .flex()
                                .items_center()
                                .gap_3()
                                .rounded(theme.radius)
                                .border_1()
                                .border_color(color)
                                .bg(theme.surface_raised)
                                .shadow_lg()
                                .text_sm()
                                .child(status_dot(color))
                                .child(message.text),
                        )
                });
                let page = self.page;
                // Someone can't get in: a red dot on the tab that says who.
                let knocking = (!entry.door.visitors().is_empty()).then_some(theme.danger);
                let tabs: Vec<AnyElement> = Page::ALL
                    .into_iter()
                    .map(|tab| {
                        Tab::new(
                            SharedString::from(format!("tab-{}", tab.label())),
                            tab.label(),
                            tab == page,
                        )
                        .dot(knocking.filter(|_| tab == Page::Friends && tab != page))
                        .on_click(cx.listener(move |shell, _e, _w, cx| shell.show(tab, cx)))
                        .into_any_element()
                    })
                    .collect();
                // The page's width: the window less the sidebar and the page's margins.
                let width = f32::from(window.viewport_size().width) - 232. - 56.;
                let height = f32::from(window.viewport_size().height);
                let content = match self.page {
                    Page::Overview => home::render(self, width, cx).into_any_element(),
                    Page::Chat => chat_page::render(self, cx).into_any_element(),
                    Page::Console => console_page::render(self, cx).into_any_element(),
                    Page::Friends => friends::render(self, width, height, cx).into_any_element(),
                    Page::Backups => backups::render(self, width, height, cx).into_any_element(),
                    Page::Settings => settings::render(self, narrow, cx).into_any_element(),
                };
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .px(px(28.))
                    .py_6()
                    .child(header)
                    .child(
                        div()
                            .flex()
                            .gap_6()
                            .border_b_1()
                            .border_color(theme.surface)
                            .children(tabs),
                    )
                    .children(detail)
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .child(content)
                            .children(message),
                    )
                    .into_any_element()
            }
            None => empty_state(error, &theme, cx).into_any_element(),
        };

        div()
            .relative()
            .size_full()
            .flex()
            .bg(theme.background)
            .text_color(theme.text)
            .font_family(theme.font.clone())
            .child(sidebar)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .when(quitting, |main| {
                        main.child(
                            div()
                                .px_6()
                                .py_3()
                                .bg(theme.surface)
                                .border_b_1()
                                .border_color(theme.busy)
                                .text_sm()
                                .child("Stopping your servers and saving their worlds before Oreyard quits…"),
                        )
                    })
                    .child(main),
            )
            .children(closing.or(deleting).or(oreyard))
    }
}

fn empty_state(
    error: Option<String>,
    theme: &Theme,
    cx: &mut Context<Shell>,
) -> impl IntoElement + use<> {
    let can_make = error.is_none();
    let (title, text) = match error {
        Some(error) => ("Couldn't read your servers".to_string(), Some(error)),
        None => ("You don't have a server yet".to_string(), None),
    };
    div().flex_1().flex().items_center().justify_center().child(
        div()
            .w(px(440.))
            .flex()
            .flex_col()
            .gap_2()
            .p_6()
            .rounded(theme.radius)
            .bg(theme.surface)
            .border_1()
            .border_color(theme.border)
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .children(text.map(|text| div().text_sm().text_color(theme.text_muted).child(text)))
            .when(can_make, |card| {
                card.child(
                    div().pt_3().child(
                        Button::new("make-world", "Make my world")
                            .primary()
                            .icon(IconName::Plus)
                            .on_click(cx.listener(|shell, _event, window, cx| {
                                shell.open_setup(false, window, cx)
                            })),
                    ),
                )
            }),
    )
}
