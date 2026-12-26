//! The window: what it shows and remembers. Around the pages is `frame`; each page draws
//! itself.

use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyElement, Context, Corners, Entity, FocusHandle, FollowMode, FontFeatures, FontWeight,
    KeyDownEvent, ListAlignment, ListState, Subscription, Window, div, linear_color_stop,
    linear_gradient, prelude::*, px,
};
use oreyard_core::{FeedKind, FriendChange, ServerKind};
use oreyard_ui::{
    Button, IconName, InputEvent, InputKey, TextInput, Theme, Toast, dialog, dialog_title,
    hold_focus,
};

use crate::commands::{self, Suggestion};
use crate::servers::{ModAction, ServerEntry, Servers};
use crate::views::frame::{self, Room};
use crate::views::join_check::JoinCheck;
use crate::views::land::{self, Scene, View, Wanted};
use crate::views::setup::{Setup, SetupEvent};
use crate::views::{
    backups, camp, chat_page, console_page, delete_dialog, friends, home, mods, pc, people,
    settings, shelf, theme_page, time,
};

/// What was copied a moment ago, so that button says "Copied".
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Copied {
    Address,
    Invite,
}

/// The pages of a world.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Home,
    Chat,
    Console,
    Friends,
    Backups,
    Mods,
    Settings,
}

impl Page {
    pub const ALL: [Page; 7] = [
        Page::Home,
        Page::Friends,
        Page::Chat,
        Page::Backups,
        Page::Mods,
        Page::Settings,
        Page::Console,
    ];

    /// The pages a world of this type has: all of them.
    pub fn of(_kind: ServerKind) -> Vec<Page> {
        Page::ALL.to_vec()
    }

    /// Its name for a world of this type: a Paper world's Mods page has plugins (Paper takes
    /// plugins, not mods).
    pub fn label_for(self, kind: ServerKind) -> &'static str {
        match (self, kind) {
            (Page::Mods, ServerKind::Paper) => "Plugins",
            (Page::Mods, ServerKind::Vanilla) => "Data packs",
            _ => self.label(),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Page::Home => "Home",
            Page::Chat => "Chat",
            Page::Console => "Console",
            Page::Friends => "Friends",
            Page::Backups => "Backups",
            Page::Mods => "Mods",
            Page::Settings => "Settings",
        }
    }

    /// What opening it is called in the anonymous numbers. Everyone sees Home.
    fn used(self) -> Option<&'static str> {
        match self {
            Page::Home => None,
            Page::Chat => Some("chat"),
            Page::Console => Some("console"),
            Page::Friends => Some("friends"),
            Page::Backups => Some("backups"),
            // The numbers aren't being extended for now.
            Page::Mods => None,
            Page::Settings => Some("settings"),
        }
    }
}

/// A question waiting for an answer, asked right where the action was.
#[derive(Clone, PartialEq, Eq)]
pub enum Confirm {
    /// Put this backup back?
    Restore(String),
    /// Delete this world? `everything`: its backups too.
    Delete { name: String, everything: bool },
    /// Disconnect Oreyard from playit.gg?
    Unlink,
    /// Disconnect Google Drive?
    DisconnectDrive,
    /// Take this friend off the list?
    Remove(String),
    /// Change these mods (restarting the world, if it's on)?
    Mods(ModAction),
}

/// How much of the ground doesn't show on the page without a world.
const GROUND_LEFT_OUT: f32 = 190.;

/// How far a sky that's only behind the bar goes on under it, fading.
const FADE: f32 = 24.;

pub struct Shell {
    pub(crate) servers: Entity<Servers>,
    /// The server chosen in the sidebar, by name.
    selected: Option<String>,
    pub(crate) page: Page,
    /// The Console tab's command box. One for the window; it types into the chosen server.
    pub(crate) command: Entity<TextInput>,
    /// The Chat tab's message box, its list of messages, and what that list is showing.
    pub(crate) chat: Entity<TextInput>,
    /// The same on Home, over your own head.
    pub(crate) say: Entity<TextInput>,
    /// The land on Home, and on the strip over the other pages.
    pub(crate) land: Scene,
    pub(crate) strip: Scene,
    /// The PC's charts are open.
    pub(crate) pc_open: bool,
    /// Which of the buttons at the bottom of Home is open.
    pub(crate) home_open: Option<shelf::Opened>,
    pub(crate) chat_list: ListState,
    pub(crate) chat_shown: Option<chat_page::Shown>,
    /// The Friends tab's name box.
    pub(crate) friend_name: Entity<TextInput>,
    /// The friend whose profile is open there.
    pub(crate) friend: Option<String>,
    /// The land there: your camp, and its gate.
    pub(crate) camp: Scene,
    pub(crate) gate: Scene,
    /// "Friend can't join?" is open there.
    pub(crate) join_check: Option<JoinCheck>,
    /// The Settings tab's box for the message under the server's name.
    pub(crate) motd: Entity<TextInput>,
    /// Which server's message is in the box, so switching servers loads the right one.
    pub(crate) motd_for: Option<String>,
    /// The Settings tab's box for the world's name, and whose name is in it.
    pub(crate) title: Entity<TextInput>,
    pub(crate) title_for: Option<String>,
    /// "Copied" shows on the button just used for a moment after copying.
    pub(crate) copied: Option<Copied>,
    pub(crate) confirm: Option<Confirm>,
    /// The Mods page: the search, and what's open.
    pub(crate) mods: mods::ModsPage,
    /// What the mods search box held, the last time it was looked at.
    mods_typed: String,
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
    /// "Restart to update" was clicked while worlds are on: they'd stop.
    restarting: bool,
    /// The pictures of the themes in the settings, and the one being tried on.
    pub(crate) themes: theme_page::ThemePage,
    /// Holds the keyboard while a question is open over the page, for Enter and Escape.
    pub(crate) dialog_focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl Shell {
    pub fn new(servers: Entity<Servers>, window: &mut Window, cx: &mut Context<Shell>) -> Shell {
        let command = cx.new(|cx| TextInput::new("Type a command", cx).bare());
        let chat = cx.new(|cx| TextInput::new("Message everyone", cx).bare());
        let say = cx.new(|cx| TextInput::new("Say something\u{2026}", cx).bare());
        let friend_name = cx.new(|cx| TextInput::new("Minecraft name", cx).bare());
        let motd = cx.new(|cx| TextInput::new("Come build with us!", cx));
        let title = cx.new(|cx| TextInput::new("Name", cx));
        let mods_page = mods::ModsPage::new(cx);
        let mods_search = mods_page.search.clone();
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
            cx.subscribe(&say, |shell, input, event: &InputEvent, cx| {
                let InputEvent::Submit(text) = event else {
                    return;
                };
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
            cx.subscribe(&title, |shell, _input, event: &InputEvent, cx| {
                let InputEvent::Submit(text) = event else {
                    return;
                };
                shell.rename(text, cx);
            }),
            // Typing in the mods search box: search once it pauses. Enter searches at once and
            // keeps what was typed; Escape empties it.
            cx.observe(&mods_search, |shell, input, cx| {
                let text = input.read(cx).text().to_string();
                if text != shell.mods_typed {
                    shell.mods_typed = text;
                    mods::ModsPage::typed(shell, cx);
                }
            }),
            cx.subscribe(
                &mods_search,
                |shell, input, event: &InputEvent, cx| match event {
                    InputEvent::Submit(text) => {
                        input.update(cx, |input, cx| input.set_text(text.clone(), cx));
                        shell.mods_typed = text.clone();
                        mods::ModsPage::search_now(shell, cx);
                    }
                    InputEvent::Key(InputKey::Escape) => {
                        input.update(cx, |input, cx| input.set_text("", cx));
                    }
                    InputEvent::Key(_) => {}
                },
            ),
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
            page: Page::Home,
            command,
            chat,
            say,
            land: Scene::default(),
            strip: Scene::default(),
            pc_open: false,
            home_open: None,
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
            camp: Scene::default(),
            gate: Scene::default(),
            join_check: None,
            motd,
            motd_for: None,
            title,
            title_for: None,
            copied: None,
            pick: 0,
            pick_for: String::new(),
            picked_by_keys: false,
            hidden_for: None,
            history: Vec::new(),
            history_at: None,
            confirm: None,
            mods: mods_page,
            mods_typed: String::new(),
            section: settings::Section::Look,
            setup: None,
            facts: None,
            closing: false,
            restarting: false,
            themes: theme_page::ThemePage::default(),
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
        } else {
            shell.start_again_after_update(cx);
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

    /// Closes the window the way its close button does: Cmd+W on a Mac.
    #[cfg(target_os = "macos")]
    pub fn close_window(&mut self, window: &mut Window, cx: &mut Context<Shell>) {
        if self.should_close(window, cx) {
            window.remove_window();
        }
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
            _ => format!("{} worlds are still on", on.len()),
        };
        let playing = people::who_is_playing(&on, servers.owner(), theme);
        let has_tray = cx.global::<crate::HasTray>().0;
        let stop = |shell: &mut Shell, cx: &mut Context<Shell>| {
            shell.closing = false;
            crate::quit(cx);
        };
        let cancel = |shell: &mut Shell, cx: &mut Context<Shell>| {
            shell.closing = false;
            cx.notify();
        };
        // A Mac brings the window back from the Dock, or the icon in the menu bar.
        let keep_words = if cfg!(target_os = "macos") {
            "Keep running"
        } else {
            "Keep on in the tray"
        };
        let keep =
            Button::new("close-keep", keep_words).on_click(cx.listener(|shell, _e, window, cx| {
                shell.closing = false;
                window.remove_window();
                cx.notify();
            }));
        let buttons = div()
            .flex()
            .justify_end()
            .gap_2()
            .child(
                Button::new("close-cancel", "Cancel")
                    .ghost()
                    .on_click(cx.listener(move |shell, _e, _w, cx| cancel(shell, cx))),
            )
            .children(has_tray.then_some(keep))
            .child(
                Button::new("close-stop", "Stop and quit")
                    .primary()
                    .on_click(cx.listener(move |shell, _e, _w, cx| stop(shell, cx))),
            );
        let body = div()
            .flex()
            .flex_col()
            .child(dialog_title(title))
            .children(playing.map(|playing| playing.mt_2()))
            .child(buttons.mt_6());
        hold_focus(dialog(460., body, cx), &self.dialog_focus).on_key_down(cx.listener(
            move |shell, event: &KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    // With the keyboard on a button, Enter presses that one.
                    "enter" if shell.dialog_focus.is_focused(window) => stop(shell, cx),
                    "escape" => cancel(shell, cx),
                    _ => {}
                }
            },
        ))
    }

    /// "Restart to update": straight away with every world off, else after asking.
    pub(crate) fn ask_to_restart(&mut self, window: &mut Window, cx: &mut Context<Shell>) {
        let on = self
            .servers
            .read(cx)
            .entries
            .iter()
            .any(ServerEntry::is_ours);
        if on {
            self.restarting = true;
            window.focus(&self.dialog_focus, cx);
            cx.notify();
        } else {
            self.servers.update(cx, crate::updates::restart);
        }
    }

    /// The question before updating stops the worlds that are on.
    fn restart_question(&self, theme: &Theme, cx: &mut Context<Shell>) -> impl IntoElement {
        let servers = self.servers.read(cx);
        let on: Vec<&ServerEntry> = servers
            .entries
            .iter()
            .filter(|entry| entry.is_ours())
            .collect();
        let title = match on.as_slice() {
            [entry] => format!("Stop {} to update?", entry.server.title()),
            _ => format!("Stop {} worlds to update?", on.len()),
        };
        let playing = people::who_is_playing(&on, servers.owner(), theme);
        let update = |shell: &mut Shell, cx: &mut Context<Shell>| {
            shell.restarting = false;
            shell.servers.update(cx, crate::updates::restart);
        };
        let later = |shell: &mut Shell, cx: &mut Context<Shell>| {
            shell.restarting = false;
            cx.notify();
        };
        let buttons = div()
            .flex()
            .justify_end()
            .gap_2()
            .child(
                Button::new("update-later", "Later")
                    .ghost()
                    .on_click(cx.listener(move |shell, _e, _w, cx| later(shell, cx))),
            )
            .child(
                Button::new("update-now", "Stop and update")
                    .primary()
                    .on_click(cx.listener(move |shell, _e, _w, cx| update(shell, cx))),
            );
        let body = div()
            .flex()
            .flex_col()
            .child(dialog_title(title))
            .children(playing.map(|playing| playing.mt_2()))
            .child(buttons.mt_6());
        hold_focus(dialog(460., body, cx), &self.dialog_focus).on_key_down(cx.listener(
            move |shell, event: &KeyDownEvent, window, cx| match event.keystroke.key.as_str() {
                "enter" if shell.dialog_focus.is_focused(window) => update(shell, cx),
                "escape" => later(shell, cx),
                _ => {}
            },
        ))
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
            if let Some((name, page)) = server {
                shell.selected = Some(name.clone());
                shell.page = *page;
            }
            shell.setup = None;
            cx.notify();
        });
        self.setup = Some((setup, subscription));
        cx.notify();
    }

    /// After a one-click update, the worlds that were on start again, and the first of them is
    /// shown.
    fn start_again_after_update(&mut self, cx: &mut Context<Shell>) {
        let Some(root) = self
            .servers
            .read(cx)
            .oreyard()
            .map(|o| o.root().to_path_buf())
        else {
            return;
        };
        let names = crate::updates::worlds_to_start_again(&root);
        if let Some(first) = names.first() {
            self.selected = Some(first.clone());
        }
        self.servers.update(cx, |servers, cx| {
            for name in &names {
                servers.start(name, cx);
            }
        });
    }

    /// For developing only (debug builds): `OREYARD_DEV_START=<server>` starts that server,
    /// `OREYARD_DEV_SELECT=<server>` picks one, and `OREYARD_DEV_PAGE=<tab>` opens a tab (with
    /// `OREYARD_DEV_SECTION=<part of the settings>`), so screens can be checked without
    /// clicking. Release builds leave this out entirely.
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
        if let Some(section) = std::env::var("OREYARD_DEV_SECTION")
            .ok()
            .and_then(|label| settings::Section::called(&label))
        {
            self.section = section;
        }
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

    /// Opens a world.
    pub(crate) fn select(&mut self, name: String, cx: &mut Context<Shell>) {
        self.selected = Some(name);
        self.confirm = None;
        self.home_open = None;
        self.mods.open = None;
        // Kinds of mods and of plugins differ.
        self.mods.kind = None;
        cx.notify();
    }

    /// How many messages from others there are that haven't been seen yet.
    pub(crate) fn unread(&self, entry: &ServerEntry, owner: Option<&str>) -> usize {
        entry
            .activity
            .feed_since(entry.chat_seen + 1)
            .filter(|item| matches!(item.kind, FeedKind::Chat(_)))
            .filter(|item| !owner.is_some_and(|owner| item.player.eq_ignore_ascii_case(owner)))
            .count()
    }

    /// Opens this person on Friends. Somebody who was once here but isn't on the list any more
    /// has no page there.
    pub(crate) fn open_friend(&mut self, name: String, cx: &mut Context<Shell>) {
        let servers = self.servers.read(cx);
        let entry = self.selected_name(cx).and_then(|name| servers.entry(&name));
        if !entry.is_some_and(|entry| friends::shows(entry, &name)) {
            return;
        }
        self.friend = Some(name);
        self.join_check = None;
        self.show(Page::Friends, cx);
    }

    pub(crate) fn show(&mut self, page: Page, cx: &mut Context<Shell>) {
        self.page = page;
        self.home_open = None;
        if let Some(part) = page.used() {
            self.servers.read(cx).used(part);
        }
        self.confirm = None;
        cx.notify();
    }

    /// Says what's in the box over your own head on Home, or leaves it there if it can't go.
    pub(crate) fn say_it(&mut self, cx: &mut Context<Shell>) {
        let text = self.say.update(cx, |input, cx| input.take(cx));
        if !self.send_chat_text(&text, cx) {
            self.say.update(cx, |input, cx| input.set_text(text, cx));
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

    /// "Save as .zip": the system's save dialog (in Downloads, named after the world), then
    /// the zip is made there.
    pub(crate) fn save_zip(&mut self, file_name: String, cx: &mut Context<Shell>) {
        let Some((name, title)) = self.selected_title(cx) else {
            return;
        };
        let suggested = format!("{}.zip", oreyard_core::zip_folder_name(&title));
        self.ask_where_to_save(suggested, "zip", cx, move |shell, dest, cx| {
            shell.servers.update(cx, |servers, cx| {
                servers.save_zip(&name, file_name, dest, cx)
            });
        });
    }

    /// "Pack for friends": the save dialog, then the friends' pack is made there.
    pub(crate) fn save_pack(&mut self, cx: &mut Context<Shell>) {
        let Some((name, title)) = self.selected_title(cx) else {
            return;
        };
        let suggested = format!(
            "{}.{}",
            oreyard_core::zip_folder_name(&title),
            oreyard_core::PACK_EXTENSION
        );
        self.ask_where_to_save(
            suggested,
            oreyard_core::PACK_EXTENSION,
            cx,
            move |shell, dest, cx| {
                shell
                    .servers
                    .update(cx, |servers, cx| servers.save_pack(&name, dest, cx));
            },
        );
    }

    /// The chosen world's name and title.
    fn selected_title(&self, cx: &gpui::App) -> Option<(String, String)> {
        let name = self.selected_name(cx)?;
        let title = self
            .servers
            .read(cx)
            .entry(&name)?
            .server
            .title()
            .to_string();
        Some((name, title))
    }

    /// The system's save dialog, in Downloads, offering `suggested`; then `save` gets the file
    /// picked, ending in `.extension`.
    fn ask_where_to_save(
        &mut self,
        suggested: String,
        extension: &'static str,
        cx: &mut Context<Shell>,
        save: impl FnOnce(&mut Shell, std::path::PathBuf, &mut Context<Shell>) + 'static,
    ) {
        let home = std::env::home_dir().unwrap_or_default();
        let downloads = home.join("Downloads");
        let folder = if downloads.is_dir() { downloads } else { home };
        // Off-screen checks have no save dialog: debug builds can be told where to save.
        #[cfg(debug_assertions)]
        if let Some(dest) = std::env::var_os("OREYARD_DEV_SAVE_TO") {
            let dest = std::path::PathBuf::from(dest).join(&suggested);
            return save(self, dest, cx);
        }
        let picked = cx.prompt_for_new_path(&folder, Some(&suggested));
        cx.spawn(async move |shell, cx| {
            let Ok(Ok(Some(mut dest))) = picked.await else {
                return;
            };
            if !dest
                .extension()
                .is_some_and(|ending| ending.eq_ignore_ascii_case(extension))
            {
                dest.as_mut_os_string().push(format!(".{extension}"));
            }
            let _ = shell.update(cx, |shell, cx| save(shell, dest, cx));
        })
        .detach();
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

    /// Puts a world's name into the name box, once each time another world is shown.
    pub(crate) fn load_title(&mut self, name: &str, title: &str, cx: &mut Context<Shell>) {
        if self.title_for.as_deref() != Some(name) {
            self.title_for = Some(name.to_string());
            self.title
                .update(cx, |input, cx| input.set_text(title.to_string(), cx));
        }
    }

    /// Gives the world that's open the name in the box. Both boxes load again afterwards:
    /// Enter empties a box, and the message may have followed the name.
    pub(crate) fn rename(&mut self, title: &str, cx: &mut Context<Shell>) {
        if let Some(name) = self.selected_name(cx) {
            self.servers
                .update(cx, |servers, cx| servers.set_title(&name, title, cx));
        }
        self.title_for = None;
        self.motd_for = None;
        cx.notify();
    }

    /// Copies the address and shows "Copied" on its button for two seconds.
    pub(crate) fn copy(&mut self, text: String, cx: &mut Context<Shell>) {
        self.servers.read(cx).used("copy_address");
        self.put_on_clipboard(text, Copied::Address, cx);
    }

    /// Copies an invite to send a friend, and shows "Copied" on its button.
    pub(crate) fn copy_invite(&mut self, text: String, cx: &mut Context<Shell>) {
        self.put_on_clipboard(text, Copied::Invite, cx);
    }

    fn put_on_clipboard(&mut self, text: String, what: Copied, cx: &mut Context<Shell>) {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
        self.copied = Some(what);
        cx.notify();
        cx.spawn(async move |shell, cx| {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            let _ = shell.update(cx, |shell, cx| {
                // Only if nothing else was copied since.
                if shell.copied == Some(what) {
                    shell.copied = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Shell>) -> impl IntoElement {
        theme_page::put_back_if_gone(self, cx);
        let theme = *Theme::of(cx);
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
        let deleting = match self.confirm.clone() {
            Some(Confirm::Delete { name, everything }) => {
                delete_dialog::render(self, name, everything, cx)
            }
            _ => None,
        };
        let pc = self.pc_open.then(|| pc::render(self, window, cx));
        let restarting = self
            .restarting
            .then(|| self.restart_question(&theme, cx).into_any_element());
        let room = Room::of(window);
        let selected = self.selected_name(cx);
        let rail = frame::rail(self, selected.as_deref(), &room, cx);
        let quitting = self.servers.read(cx).quitting;
        let panel = match &selected {
            Some(name) => self.panel(name, &room, window, cx),
            None if self.page == Page::Settings => {
                settings::without_a_world(self, &room, window, cx).into_any_element()
            }
            None => self.empty_land(&room, window, cx),
        };

        div()
            .relative()
            .size_full()
            .flex()
            .bg(theme.rail)
            .text_color(theme.foreground)
            .font_family(theme.font)
            .font_features(equal_digits())
            .text_size(px(14.))
            .line_height(px(20.))
            .child(rail)
            .child(
                div()
                    .relative()
                    .flex_none()
                    .w(px(room.width))
                    .h(px(room.height))
                    .mt(px(frame::EDGE))
                    .rounded(theme.radius_panel)
                    .bg(theme.background)
                    .flex()
                    .flex_col()
                    .child(panel)
                    .children(quitting.then(|| {
                        div()
                            .absolute()
                            .bottom_6()
                            .left_0()
                            .right_0()
                            .flex()
                            .justify_center()
                            .child(Toast::new("Saving your worlds\u{2026}", true))
                    }))
                    // The panel's edge, over the land.
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .rounded(theme.radius_panel)
                            .border_1()
                            .border_color(theme.border),
                    ),
            )
            .children(closing.or(restarting).or(deleting).or(pc))
    }
}

impl Shell {
    /// A world: the land, the bar over it, and the page that's open.
    fn panel(
        &mut self,
        name: &str,
        room: &Room,
        window: &mut Window,
        cx: &mut Context<Shell>,
    ) -> AnyElement {
        let theme = *Theme::of(cx);
        let Some(entry) = self.servers.read(cx).entry(name) else {
            return div().into_any_element();
        };
        let paint = land::paint_for(entry, &theme);
        let sky = theme.sky;
        // Messages ("Riya can join now.") float over the bottom of the page instead of pushing
        // it: nothing moves under the pointer when they come and go.
        // Over the box to type in, on the pages that have one.
        let types = matches!(self.page, Page::Chat | Page::Console);
        // On Mods: over the shop when the shelf is beside it, else above Pack for friends.
        let (left, raised) = match self.page {
            Page::Mods => match mods::shop_starts_at(room.width - 2. * room.side()) {
                Some(shop) => (room.side() + shop, false),
                None => (0., true),
            },
            _ => (0., types),
        };
        let message = entry.message.clone().map(|message| {
            div()
                .absolute()
                .bottom(px(if raised { 84. } else { 24. }))
                .left(px(left))
                .right_0()
                .flex()
                .justify_center()
                .child(Toast::new(message.text, message.good))
        });
        let strip = room.strip(!paint.asleep);
        if self.page == Page::Chat {
            self.servers
                .update(cx, |servers, _cx| servers.chat_seen(name, time::now()));
        }
        let content = if self.page == Page::Home {
            home::render(self, room, &sky, window, cx)
        } else {
            // A strip that's only as high as the bar is sky: it fades away under it.
            let low = strip < 100.;
            let fade = if low { FADE } else { 0. };
            let wanted = Wanted {
                view: View::Strip,
                paint,
                width: room.width,
                height: strip + fade,
                scale: window.scale_factor(),
            };
            let mut scene = std::mem::take(&mut self.strip);
            scene.want(wanted, |shell| &mut shell.strip, cx);
            self.strip = scene;
            let people = home::people_on_the_strip(self, name, room, strip, window, cx);
            let top = strip + if low { 12. } else { 4. };
            let round = Corners {
                top_left: theme.radius_panel,
                top_right: theme.radius_panel,
                ..Corners::default()
            };
            // The page's own size: what's left under the strip.
            let (width, height) = (
                room.width - 2. * room.side(),
                room.height - top - room.side(),
            );
            let page = match self.page {
                Page::Home => unreachable!("drawn above"),
                Page::Chat => chat_page::render(self, width, window, cx).into_any_element(),
                Page::Console => console_page::render(self, window, cx).into_any_element(),
                Page::Friends => friends::render(self, width, height, window, cx),
                Page::Backups => backups::render(self, width, height, cx).into_any_element(),
                Page::Mods => mods::render(self, width, window, cx),
                Page::Settings => settings::render(self, width, window, cx).into_any_element(),
            };
            div()
                .absolute()
                .inset_0()
                .children(self.strip.draw(round))
                .when(low, |page| {
                    page.child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .top(px(strip - FADE))
                            .h(px(2. * FADE + 1.))
                            .bg(linear_gradient(
                                180.,
                                linear_color_stop(theme.background.opacity(0.), 0.),
                                linear_color_stop(theme.background, 1.),
                            )),
                    )
                })
                .children(people)
                .child(
                    div()
                        .absolute()
                        .left(px(room.side()))
                        .right(px(room.side()))
                        .top(px(top))
                        .bottom(px(room.side()))
                        .flex()
                        .flex_col()
                        .child(page),
                )
                .into_any_element()
        };
        let Some(entry) = self.servers.read(cx).entry(name) else {
            return content;
        };
        let bar = frame::bar(self, entry, room, &sky, cx).into_any_element();
        div()
            .absolute()
            .inset_0()
            .child(content)
            .child(bar)
            .children(message)
            .into_any_element()
    }
}

impl Shell {
    /// No world yet: empty land, you beside the fire, and the button that makes one.
    fn empty_land(
        &mut self,
        room: &Room,
        window: &mut Window,
        cx: &mut Context<Shell>,
    ) -> AnyElement {
        let theme = *Theme::of(cx);
        let sky = theme.sky;
        let wanted = Wanted {
            view: View::Field { camp: false },
            paint: land::bare_land(&theme),
            width: room.width,
            // Taller than the page: a lot of this picture is ground, and nothing lies on that here.
            height: room.height + GROUND_LEFT_OUT,
            scale: window.scale_factor(),
        };
        let mut scene = std::mem::take(&mut self.land);
        scene.want(wanted, |shell| &mut shell.land, cx);
        let servers = self.servers.read(cx);
        let (owner, error) = (servers.owner().map(str::to_string), servers.error.clone());
        let you = scene.painted().zip(owner).map(|(painted, owner)| {
            let at = painted.fire() + camp::YOURS;
            div()
                .absolute()
                .left(px(at - land::TALL / 4.))
                .top(px(painted.ground(at) - land::TALL))
                .child(land::little_person(&owner, land::TALL, -1, window, cx))
        });
        let picture = div()
            .absolute()
            .top_0()
            .left_0()
            .w_full()
            // Down to where the panel's round corners begin: below that it's all one colour.
            .h(px(room.height) - theme.radius_panel)
            .overflow_hidden()
            .children(scene.draw(theme.radius_panel));
        self.land = scene;

        let small = room.small() || room.low();
        let (top, size, line) = if small {
            (76., 24., 32.)
        } else {
            (108., 40., 48.)
        };
        let title = match error {
            Some(_) => "Couldn't read your worlds",
            None => "Make your world",
        };
        let button = match error {
            Some(_) => Button::new("read-again", "Try again").on_click(cx.listener(
                |shell, _event, _window, cx| {
                    shell.servers.update(cx, |servers, cx| servers.refresh(cx));
                },
            )),
            None => Button::new("make-world", "New world")
                .icon(IconName::Plus)
                .on_click(
                    cx.listener(|shell, _event, window, cx| shell.open_setup(false, window, cx)),
                ),
        };
        let words = div()
            .absolute()
            .left(px(room.side()))
            .top(px(top))
            .max_w(px(room.width - 2. * room.side()))
            .text_color(sky.foreground)
            .flex()
            .flex_col()
            .items_start()
            .child(
                div()
                    .text_size(px(size))
                    .line_height(px(line))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .children(error.map(|error| {
                div()
                    .mt_2()
                    .max_w(px(640.))
                    .text_size(px(16.))
                    .line_height(px(24.))
                    .child(error)
            }))
            .child(
                div()
                    .mt(px(if small { 12. } else { 16. }))
                    .child(button.primary().huge()),
            );
        div()
            .absolute()
            .inset_0()
            .child(picture)
            .children(you)
            .child(words)
            .into_any_element()
    }
}

/// Digits that are all equally wide, so numbers that change don't wobble.
pub(crate) fn equal_digits() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".into(), 1)]))
}
