//! The window's frame: the server list on the left, and for the chosen server its header and
//! tabs, with the chosen tab below.

use std::time::Duration;

use gpui::{
    AnyElement, Context, ElementId, Entity, FontWeight, SharedString, Subscription, Window, div,
    prelude::*, px,
};
use oreyard_core::FriendChange;
use oreyard_ui::{Button, Icon, IconName, InputEvent, Tab, TextInput, Theme, status_dot};

use crate::servers::{ServerEntry, Servers};
use crate::views::setup::{Setup, SetupEvent};
use crate::views::{backups, console_page, friends, home, settings, status};

/// The tabs of a server.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Overview,
    Console,
    Friends,
    Backups,
    Settings,
}

impl Page {
    const ALL: [Page; 5] = [
        Page::Overview,
        Page::Console,
        Page::Friends,
        Page::Backups,
        Page::Settings,
    ];

    fn label(self) -> &'static str {
        match self {
            Page::Overview => "Overview",
            Page::Console => "Console",
            Page::Friends => "Friends",
            Page::Backups => "Backups",
            Page::Settings => "Settings",
        }
    }
}

/// A question waiting for an answer, asked right where the action was.
#[derive(Clone, PartialEq, Eq)]
pub enum Confirm {
    /// Put this backup back?
    Restore(String),
    /// Delete the server (keeping its backups)?
    Delete,
    /// Delete its backups too? The second question.
    DeleteEverything,
}

pub struct Shell {
    pub(crate) servers: Entity<Servers>,
    /// The server chosen in the sidebar, by name.
    selected: Option<String>,
    pub(crate) page: Page,
    /// The Console tab's command box. One for the window; it types into the chosen server.
    pub(crate) command: Entity<TextInput>,
    /// The Friends tab's name box.
    pub(crate) friend_name: Entity<TextInput>,
    /// The Settings tab's box for the message under the server's name.
    pub(crate) motd: Entity<TextInput>,
    /// Which server's message is in the box, so switching servers loads the right one.
    motd_for: Option<String>,
    /// "Copied" shows on the invite button for a moment after copying.
    pub(crate) copied: bool,
    pub(crate) confirm: Option<Confirm>,
    /// The first-run screens (or making another server), covering the window while open.
    setup: Option<(Entity<Setup>, Subscription)>,
    _subscriptions: Vec<Subscription>,
}

impl Shell {
    pub fn new(servers: Entity<Servers>, window: &mut Window, cx: &mut Context<Shell>) -> Shell {
        let command =
            cx.new(|cx| TextInput::new("Type a command, like say hello or time set day", cx));
        let friend_name = cx.new(|cx| TextInput::new("Friend's exact Minecraft name", cx));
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
                let InputEvent::Submit(text) = event;
                shell.send(text, cx);
            }),
            cx.subscribe(&friend_name, |shell, input, event: &InputEvent, cx| {
                let InputEvent::Submit(text) = event;
                // Enter empties the box; the name goes back until the friend is on the list.
                input.update(cx, |input, cx| input.set_text(text.clone(), cx));
                shell.add_friend(text, cx);
            }),
            cx.subscribe(&motd, |shell, _input, event: &InputEvent, cx| {
                let InputEvent::Submit(text) = event;
                shell.set_property("motd", text, cx);
                // Enter empties the box (right for commands); put the saved message back.
                shell.motd_for = None;
            }),
        ];
        // "Playing now · 48 min" has to tick on: once a minute, redraw if anyone is on.
        cx.spawn(async move |shell, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_secs(30))
                    .await;
                let alive = shell.update(cx, |shell, cx| {
                    let someone_on = shell
                        .servers
                        .read(cx)
                        .entries
                        .iter()
                        .any(|entry| !entry.activity.online().is_empty());
                    if someone_on {
                        cx.notify();
                    }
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
            friend_name,
            motd,
            motd_for: None,
            copied: false,
            confirm: None,
            setup: None,
            _subscriptions: subscriptions,
        };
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

    pub(crate) fn send(&mut self, command: &str, cx: &mut Context<Shell>) {
        if let Some(name) = self.selected_name(cx) {
            self.servers
                .update(cx, |servers, cx| servers.send(&name, command, cx));
        }
    }

    pub(crate) fn show(&mut self, page: Page, cx: &mut Context<Shell>) {
        self.page = page;
        self.confirm = None;
        cx.notify();
    }

    pub(crate) fn add_friend(&mut self, player: &str, cx: &mut Context<Shell>) {
        let player = player.trim().to_string();
        let Some(name) = self.selected_name(cx) else {
            return;
        };
        if player.is_empty() {
            return;
        }
        self.servers.update(cx, |servers, cx| {
            servers.change_friends(&name, FriendChange::Add(player), cx)
        });
    }

    pub(crate) fn set_property(&mut self, key: &str, value: &str, cx: &mut Context<Shell>) {
        if let Some(name) = self.selected_name(cx) {
            self.servers.update(cx, |servers, cx| {
                servers.set_property(&name, key, value, cx)
            });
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
        let items: Vec<AnyElement> = servers
            .entries
            .iter()
            .map(|entry| {
                let name = entry.server.name.clone();
                let is_selected = selected == Some(name.as_str());
                let (word, color) = status::entry_label(entry, &theme);
                let running = color == theme.success || color == theme.busy;
                // While friends are on, the sidebar says how many: worth a look.
                let on = entry.activity.online().len();
                let word = if on > 0 {
                    format!("{on} on")
                } else {
                    word.to_string()
                };
                div()
                    .id(ElementId::Name(SharedString::from(format!("side-{name}"))))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px_3()
                    .py(px(10.))
                    .rounded(theme.radius_small)
                    .text_sm()
                    .cursor_pointer()
                    .when(is_selected, |item| {
                        item.bg(theme.surface).font_weight(FontWeight::SEMIBOLD)
                    })
                    .when(!is_selected, |item| {
                        item.hover(|style| style.bg(theme.background))
                    })
                    .child(status_dot(if running { color } else { theme.text_faint }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(entry.server.title().to_string()),
                    )
                    .when(running, |item| {
                        item.child(div().text_xs().text_color(theme.text_muted).child(word))
                    })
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
            .child(div().flex_1())
            .child(
                Button::new("new-server", "New server")
                    .icon(IconName::Plus)
                    .full_width()
                    .on_click(
                        cx.listener(|shell, _event, window, cx| {
                            shell.open_setup(false, window, cx)
                        }),
                    ),
            )
    }

    fn header(&self, entry: &ServerEntry, cx: &Context<Shell>) -> impl IntoElement + use<> {
        let theme = Theme::of(cx).clone();
        let config = &entry.server.config;
        let name = entry.server.name.clone();
        let (word, color) = status::entry_label(entry, &theme);
        let servers = self.servers.clone();
        let on = entry.activity.online().len();
        let playing = match on {
            0 => String::new(),
            1 => "  ·  1 friend playing".to_string(),
            n => format!("  ·  {n} friends playing"),
        };

        let button = if entry.can_stop() {
            Button::new("stop", "Stop")
                .icon(IconName::Stop)
                .on_click(move |_event, _window, cx| servers.update(cx, |s, cx| s.stop(&name, cx)))
                .into_any_element()
        } else if entry.can_start() {
            Button::new("start", "Start")
                .primary()
                .icon(IconName::Play)
                .on_click(move |_event, _window, cx| servers.update(cx, |s, cx| s.start(&name, cx)))
                .into_any_element()
        } else {
            let busy = if entry.is_ours() { "Stop" } else { "Start" };
            Button::new("busy", busy).disabled(true).into_any_element()
        };

        let initial = entry
            .server
            .title()
            .chars()
            .next()
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_default();

        div()
            .flex()
            .items_center()
            .gap_4()
            .child(
                div()
                    .size(px(56.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(theme.radius)
                    .bg(theme.surface)
                    .border_1()
                    .border_color(theme.border)
                    .text_2xl()
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme.accent)
                    .child(initial),
            )
            .child(
                div()
                    .flex_1()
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
                            .child(
                                div()
                                    .flex_none()
                                    .text_color(color)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(word),
                            )
                            // The rest ends in "…" when the window is too narrow, instead of
                            // running under the Start/Stop button.
                            .child(div().min_w_0().truncate().child(format!(
                                "·  {} {}  ·  {} of memory{playing}",
                                config.kind,
                                config.version,
                                status::memory(config.memory_mb)
                            ))),
                    ),
            )
            .child(button)
    }
}

/// The Oreyard diamond: orange, with a lighter one inside.
pub fn logo(theme: &Theme) -> impl IntoElement + use<> {
    div()
        .relative()
        .size(px(22.))
        .flex_none()
        .child(
            Icon::new(IconName::Diamond)
                .size(px(22.))
                .color(theme.accent),
        )
        .child(
            div()
                .absolute()
                .top(px(5.5))
                .left(px(5.5))
                .child(Icon::new(IconName::Diamond).size(px(11.)).color(theme.busy)),
        )
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Shell>) -> impl IntoElement {
        let theme = Theme::of(cx).clone();
        if let Some((setup, _)) = &self.setup {
            return div().size_full().child(setup.clone());
        }
        let narrow = window.viewport_size().width < px(1000.);
        let selected = self.selected_name(cx);
        let sidebar = self.sidebar(selected.as_deref(), cx);

        let servers = self.servers.read(cx);
        let quitting = servers.quitting;
        let error = servers.error.clone();
        let main: AnyElement = match selected.as_deref().and_then(|name| servers.entry(name)) {
            Some(entry) => {
                let header = self.header(entry, cx).into_any_element();
                let detail = status::detail(&entry.status).map(|text| {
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
                let tabs: Vec<AnyElement> = Page::ALL
                    .into_iter()
                    .map(|tab| {
                        Tab::new(
                            SharedString::from(format!("tab-{}", tab.label())),
                            tab.label(),
                            tab == page,
                        )
                        .on_click(cx.listener(move |shell, _e, _w, cx| shell.show(tab, cx)))
                        .into_any_element()
                    })
                    .collect();
                let content = match self.page {
                    Page::Overview => home::render(self, narrow, cx).into_any_element(),
                    Page::Console => console_page::render(self, cx).into_any_element(),
                    Page::Friends => friends::render(self, narrow, cx).into_any_element(),
                    Page::Backups => backups::render(self, narrow, cx).into_any_element(),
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
    }
}

fn empty_state(
    error: Option<String>,
    theme: &Theme,
    cx: &mut Context<Shell>,
) -> impl IntoElement + use<> {
    let can_make = error.is_none();
    let (title, text) = match error {
        Some(error) => ("Couldn't read your servers".to_string(), error),
        None => (
            "You don't have a server yet".to_string(),
            "Make a world, and play in it with your friends.".to_string(),
        ),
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
            .child(div().text_sm().text_color(theme.text_muted).child(text))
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
