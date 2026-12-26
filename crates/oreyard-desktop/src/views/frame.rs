//! What's around every page: the rail with your worlds on the left, and the bar on top with
//! the world's name, its pages, and how friends get in.

use gpui::{
    AnyElement, BoxShadow, Context, ElementId, FontWeight, IntoElement, SharedString, Window, div,
    prelude::*, px,
};
use oreyard_ui::{Avatar, Button, Icon, IconName, Nav, NavItem, Sky, Theme, fade, focus_ring, tip};

use crate::servers::ServerEntry;
use crate::updates::Updating;
use crate::views::people::server_icon;
use crate::views::shell::{Copied, Page, Shell};
use crate::views::{settings, status};

/// The space between the panel and the window's edge.
pub const EDGE: f32 = 8.;
/// The bar: how far down it starts, and how high it is.
pub const BAR_TOP: f32 = 14.;
pub const BAR: f32 = 48.;
/// The room for the world's name, unless there's more.
const NAME: f32 = 232.;

/// The narrowest panel with room to say how far the address reaches. Below it, the world's
/// name comes first: at 1100 wide (the window Oreyard opens at) it was cut to "Sunn…".
const REACH: f32 = 1160.;

/// The narrowest panel where Copy has its word; below it, the icon (and the address in its
/// tooltip), so a half-screen window still shows the world's name.
const COPY_WORD: f32 = 940.;

/// How much room there is, worked out from the window's size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    /// The rail's width.
    pub rail: f32,
    /// The panel: everything but the rail.
    pub width: f32,
    pub height: f32,
}

impl Room {
    pub fn of(window: &Window) -> Room {
        let size = window.viewport_size();
        Room::new(size.width.into(), size.height.into())
    }

    fn new(width: f32, height: f32) -> Room {
        let rail = if width < 900. { 56. } else { 72. };
        Room {
            rail,
            width: width - rail - EDGE,
            height: height - 2. * EDGE,
        }
    }

    /// The smallest windows: only what's needed.
    pub fn small(&self) -> bool {
        self.width < 860.
    }

    /// Room for the address next to the pages.
    pub fn wide(&self) -> bool {
        self.width >= 1240.
    }

    /// A low window: one line where there'd be more.
    pub fn low(&self) -> bool {
        self.height < 620.
    }

    /// From the panel's edge to what's in it.
    pub fn side(&self) -> f32 {
        if self.small() { 16. } else { 24. }
    }

    /// How high the land is behind the bar on every page but Home. With the world off
    /// there's nobody to see, so it's only as high as the bar.
    pub fn strip(&self, on: bool) -> f32 {
        if self.low() || !on {
            BAR_TOP + BAR + 6.
        } else if self.height < 780. {
            156.
        } else {
            162.
        }
    }
}

/// The rail: your worlds, a new one, an update, and you.
/// The way to a newer Oreyard: download it (or its page, where Oreyard can't update itself),
/// how far the download is, then restart into it.
fn update_button(
    newer: &oreyard_core::NewVersion,
    updating: Option<Updating>,
    cx: &mut Context<Shell>,
) -> Button {
    let version = &newer.version;
    let start =
        cx.listener(|shell, _event, _window, cx| shell.servers.update(cx, crate::updates::start));
    match updating {
        Some(Updating::Downloading(percent)) => Button::only_icon(
            "update",
            IconName::Download,
            format!("Downloading\u{2026} {percent}%"),
        )
        .progress(f32::from(percent) / 100.),
        Some(Updating::Ready(_)) => Button::only_icon(
            "update",
            IconName::Refresh,
            format!("Restart to update to {version}"),
        )
        .primary()
        .on_click(cx.listener(|shell, _event, window, cx| shell.ask_to_restart(window, cx))),
        Some(Updating::Failed) => Button::only_icon(
            "update",
            IconName::Download,
            format!("Couldn't download Oreyard {version}. Try again"),
        )
        .primary()
        .on_click(start),
        None => Button::only_icon("update", IconName::Download, format!("Update to {version}"))
            .primary()
            .on_click(start),
    }
}

pub fn rail(
    shell: &Shell,
    selected: Option<&str>,
    room: &Room,
    cx: &mut Context<Shell>,
) -> impl IntoElement + use<> {
    let theme = *Theme::of(cx);
    let servers = shell.servers.read(cx);
    let owner = servers.owner().map(str::to_string);
    let newer = servers.newer.clone();
    let updating = servers.updating.clone();
    let size = if room.rail < 72. { 36. } else { 44. };
    let worlds: Vec<AnyElement> = servers
        .entries
        .iter()
        .map(|entry| world(entry, selected == Some(entry.name()), size, &theme, cx))
        .collect();
    let ring = focus_ring(&theme);
    let (wash, bright) = (theme.hover, theme.foreground);
    let new = div()
        .id("new-world")
        .size(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(12.))
        .border_1()
        .border_dashed()
        .border_color(theme.ring)
        .text_color(theme.muted_foreground)
        .cursor_pointer()
        .tab_index(0)
        .focus_visible(move |style| style.shadow(ring))
        .hover(move |style| style.bg(wash).text_color(bright))
        .tooltip(tip("New world"))
        .child(Icon::new(IconName::Plus))
        .on_click(cx.listener(|shell, _event, window, cx| shell.open_setup(false, window, cx)));
    let ring = focus_ring(&theme);
    div()
        .w(px(room.rail))
        .flex_none()
        .h_full()
        .py_4()
        .flex()
        .flex_col()
        .items_center()
        .child(crate::logo::mark(32.))
        // As many worlds as there are; more than fit can be scrolled.
        .child(
            div()
                .id("worlds")
                .mt_4()
                .w_full()
                .flex_1()
                .min_h_0()
                .py_1()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .items_center()
                .gap_3()
                .children(worlds)
                .child(new),
        )
        .children(newer.map(|newer| div().pb_3().child(update_button(&newer, updating, cx))))
        .children(owner.map(|owner| {
            div()
                .id("owner")
                .flex_none()
                .rounded(px(9.))
                .cursor_pointer()
                .tab_index(0)
                .focus_visible(move |style| style.shadow(ring))
                .tooltip(tip(owner.clone()))
                .child(Avatar::new(&owner, 36.))
                .on_click(cx.listener(|shell, _event, _window, cx| {
                    shell.section = settings::Section::Theme;
                    shell.show(Page::Settings, cx);
                }))
        }))
}

/// One world on the rail: its icon, with a dot when it's on. The one that's open has a ring.
fn world(
    entry: &ServerEntry,
    selected: bool,
    size: f32,
    theme: &Theme,
    cx: &Context<Shell>,
) -> AnyElement {
    let name = entry.name().to_string();
    let (word, color) = status::entry_label(entry, theme);
    let shows = entry.is_running() || status::is_problem(&entry.status);
    let dot = shows.then(|| {
        fade(
            format!("rail-{name}-{word}"),
            div()
                .absolute()
                .right(px(-5.))
                .bottom(px(-5.))
                .size(px(14.))
                .rounded_full()
                .border_3()
                .border_color(theme.rail)
                .bg(color),
        )
    });
    let on = entry.activity.online().len();
    let about = match on {
        0 => format!("{} · {word}", entry.server.title()),
        _ => format!("{} · {on} playing", entry.server.title()),
    };
    // A gap in the rail's colour, and a ring around that.
    let picked = vec![
        BoxShadow::new(px(0.), px(0.), theme.foreground).spread_radius(px(4.)),
        BoxShadow::new(px(0.), px(0.), theme.rail).spread_radius(px(2.)),
    ];
    let ring = focus_ring(theme);
    div()
        .id(ElementId::Name(SharedString::from(format!("rail-{name}"))))
        .relative()
        .flex_none()
        .rounded(px(12.))
        .cursor_pointer()
        .tab_index(0)
        .when(selected, |world| world.shadow(picked))
        .when(!selected, |world| {
            world
                .opacity(0.8)
                .hover(|style| style.opacity(1.))
                .focus_visible(move |style| style.shadow(ring))
        })
        .tooltip(tip(about))
        .child(server_icon(entry, size, px(12.), theme))
        .children(dot)
        .on_click(cx.listener(move |shell, _event, _window, cx| shell.select(name.clone(), cx)))
        .into_any_element()
}

/// The bar: which world, its pages, and the way in.
pub fn bar(
    shell: &Shell,
    entry: &ServerEntry,
    room: &Room,
    sky: &Sky,
    cx: &Context<Shell>,
) -> impl IntoElement + use<> {
    let page = shell.page;
    let knocking = !entry.door.visitors().is_empty();
    let unread = shell.unread(entry, shell.servers.read(cx).owner());
    let shown = Page::of(entry.server.config.kind);
    let pages = shown.iter().copied().map(|item| {
        NavItem::new(item.label_for(entry.server.config.kind))
            .dot(item == Page::Friends && knocking && item != page)
            .count(if item == Page::Chat && item != page {
                unread
            } else {
                0
            })
    });
    let picked = shown.iter().position(|item| *item == page).unwrap_or(0);
    let nav = Nav::new("pages", pages, picked, *sky)
        .tight(!room.wide())
        .on_pick({
            let shell = cx.entity().downgrade();
            move |index, _window, cx| {
                let _ = shell.update(cx, |shell, cx| shell.show(shown[index], cx));
            }
        });
    div()
        .absolute()
        .top(px(BAR_TOP))
        .left(px(room.side()))
        .right(px(room.side()))
        .h(px(BAR))
        .flex()
        .items_center()
        .gap_4()
        .text_color(sky.foreground)
        // Equal parts left and right keep the pages in the middle, while there's room. Without,
        // the pages start at a fixed place, so that they stay put when the right end changes.
        .child(
            div()
                .min_w_0()
                .map(|left| match room.wide() {
                    true => left.flex_1(),
                    false if room.small() => left.flex_none(),
                    // In the last resort the name gives way, never the buttons.
                    false => left.w(px(NAME)).flex_shrink(1.).min_w(px(40.)),
                })
                .child(who(entry, room, sky, cx)),
        )
        .child(nav)
        .when(!room.wide(), |bar| bar.child(div().flex_1()))
        .child(
            div()
                .when(room.wide(), |right| right.flex_1())
                .flex()
                .justify_end()
                .child(way_in(shell, entry, room, sky, cx)),
        )
}

/// Which world this is, and how it's doing.
fn who(
    entry: &ServerEntry,
    room: &Room,
    sky: &Sky,
    cx: &Context<Shell>,
) -> impl IntoElement + use<> {
    let theme = *Theme::of(cx);
    let (word, color) = status::entry_label(entry, &theme);
    let title = entry.server.title().to_string();
    // Friends need the same Minecraft.
    let state = status::since(entry).unwrap_or_else(|| word.to_string());
    let state = format!("{state} · {}", entry.server.config.version);
    let icon = div()
        .id("world-icon")
        .flex_none()
        .when(room.small(), |icon| {
            icon.tooltip(tip(format!("{title} · {state}")))
        })
        .child(server_icon(entry, 40., theme.radius_small, &theme));
    div()
        .flex()
        .items_center()
        .gap_3()
        .min_w_0()
        .child(icon)
        .when(!room.small(), |who| {
            who.child(
                div()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(px(16.))
                            .line_height(px(20.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .truncate()
                            .child(title),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(sky.muted)
                            .child(status::mark(entry, color, sky.muted))
                            .child(fade(
                                format!("state-{word}"),
                                div().min_w_0().truncate().child(state),
                            )),
                    ),
            )
        })
}

/// The right end of the bar. On: the address friends join at, how far it reaches, and Stop.
/// Off: Start, unless the page has a bigger one.
fn way_in(
    shell: &Shell,
    entry: &ServerEntry,
    room: &Room,
    sky: &Sky,
    cx: &Context<Shell>,
) -> AnyElement {
    let servers = shell.servers.clone();
    let name = entry.name().to_string();
    let start = |label: &str| {
        Button::new("start", label.to_string())
            .icon(IconName::Play)
            .primary()
            .large()
    };
    if entry.can_start() {
        if shell.page == Page::Home {
            return div().into_any_element();
        }
        return start("Start")
            .on_click(move |_event, _window, cx| {
                servers.update(cx, |servers, cx| servers.start(&name, cx))
            })
            .into_any_element();
    }
    let stop = entry.can_stop().then(|| {
        let button = match room.wide() {
            true => Button::new("stop", "Stop").icon(IconName::Stop),
            false => Button::only_icon("stop", IconName::Stop, "Stop"),
        };
        button
            .on_sky(*sky)
            .bar()
            .on_click(move |event, _window, cx| {
                // Start was right here: the second click of a double click isn't for Stop.
                if event.click_count() < 2 {
                    servers.update(cx, |servers, cx| servers.stop(&name, cx))
                }
            })
    });
    let address = entry.is_up().then(|| address(shell, entry, room, sky, cx));
    fade(
        format!("way-in-{}", entry.is_up()),
        div()
            .flex()
            .items_center()
            .gap_2()
            .children(address)
            .children(stop),
    )
    .into_any_element()
}

/// Where friends join, how far that reaches, and a button to copy it.
fn address(
    shell: &Shell,
    entry: &ServerEntry,
    room: &Room,
    sky: &Sky,
    cx: &Context<Shell>,
) -> AnyElement {
    let theme = *Theme::of(cx);
    let servers = shell.servers.read(cx);
    let address = servers.address_for_friends(entry);
    let to_copy = address.clone();
    let copied = shell.copied == Some(Copied::Address);
    // On Home, with the world on, this is the one thing to do.
    let icon = if copied {
        IconName::Check
    } else {
        IconName::Copy
    };
    let copy = if room.width >= COPY_WORD {
        Button::new("copy-address", if copied { "Copied" } else { "Copy" }).icon(icon)
    } else {
        Button::only_icon("copy-address", icon, format!("Copy {address}"))
    };
    let copy = match shell.page {
        Page::Home => copy.primary(),
        _ => copy.on_sky(*sky),
    };
    let copy = div()
        .id("copy")
        .when(!room.wide(), |copy| copy.tooltip(tip(address.clone())))
        .child(copy.on_click(
            cx.listener(move |shell, _event, _window, cx| shell.copy(to_copy.clone(), cx)),
        ));
    // The address, plus a link that shows a friend how to join.
    let invite = servers.invite_for(entry).map(|message| {
        let invited = shell.copied == Some(Copied::Invite);
        let icon = if invited {
            IconName::Check
        } else {
            IconName::People
        };
        let button = match room.wide() {
            true => {
                Button::new("copy-invite", if invited { "Copied" } else { "Invite" }).icon(icon)
            }
            false => Button::only_icon("copy-invite", icon, "Copy invite"),
        };
        button.on_sky(*sky).on_click(
            cx.listener(move |shell, _event, _window, cx| shell.copy_invite(message.clone(), cx)),
        )
    });
    let scope = (room.width >= REACH).then(|| reach(shell, entry, sky, cx));
    div()
        .h(px(BAR))
        .pl(px(if scope.is_some() { 14. } else { 5. }))
        .pr(px(5.))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(14.))
        .rounded(theme.radius)
        .border_1()
        .border_color(sky.line)
        .bg(sky.panel)
        .when_some(scope, |group, scope| {
            group.child(
                div()
                    .flex()
                    .flex_col()
                    .when(room.wide(), |lines| {
                        lines.child(
                            div()
                                .font_family(theme.mono_font)
                                .text_size(px(13.))
                                .line_height(px(18.))
                                .font_weight(FontWeight::MEDIUM)
                                .whitespace_nowrap()
                                .child(address.clone()),
                        )
                    })
                    .child(scope),
            )
        })
        .child(copy)
        .children(invite)
        .into_any_element()
}

/// How far the address reaches: the people at home, or anyone. When it's only home, clicking
/// it sets up "From anywhere" (approved on playit.gg).
fn reach(
    shell: &Shell,
    entry: &ServerEntry,
    sky: &Sky,
    cx: &Context<Shell>,
) -> impl IntoElement + use<> {
    let theme = *Theme::of(cx);
    let servers = shell.servers.read(cx);
    let internet = &servers.internet;
    let name = entry.name().to_string();
    let anywhere = servers.internet_address(entry).is_some();
    let model = shell.servers.clone();
    let line = move |icon: IconName, words: &'static str| {
        div()
            .id("reach")
            .flex()
            .items_center()
            .gap(px(5.))
            .text_size(px(12.))
            .line_height(px(16.))
            .text_color(sky.muted)
            .whitespace_nowrap()
            .child(Icon::new(icon).size(px(12.)).color(sky.muted))
            .child(words)
    };
    let bright = sky.foreground;
    let clickable = |line: gpui::Stateful<gpui::Div>| {
        line.rounded(px(4.))
            .cursor_pointer()
            .tab_index(0)
            .hover(move |style| style.text_color(bright))
            .focus_visible({
                let ring = focus_ring(&theme);
                move |style| style.shadow(ring)
            })
    };
    if anywhere {
        return line(IconName::Globe, "From anywhere").into_any_element();
    }
    if let Some((url, _)) = internet.linking.clone() {
        return div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                clickable(line(IconName::Globe, "Approve on playit.gg"))
                    .on_click(move |_event, _window, cx| cx.open_url(&url)),
            )
            .child(
                div()
                    .id("cancel-playit")
                    .cursor_pointer()
                    .tooltip(tip("Cancel"))
                    .child(Icon::new(IconName::Cross).size(px(12.)).color(sky.muted))
                    .on_click(move |_event, _window, cx| {
                        model.update(cx, |servers, cx| servers.cancel_link(cx))
                    }),
            )
            .into_any_element();
    }
    if entry.is_ours() && !internet.linked {
        return clickable(line(IconName::Wifi, "Your Wi\u{2011}Fi only"))
            .tooltip(tip("Let friends join from anywhere"))
            .on_click(move |_event, _window, cx| {
                let url = model.update(cx, |servers, cx| servers.link_playit(&name, cx));
                if let Some(url) = url {
                    cx.open_url(&url);
                }
            })
            .into_any_element();
    }
    let problem = internet.problems.get(&name).cloned();
    line(IconName::Wifi, "Your Wi\u{2011}Fi only")
        .when_some(problem, |line, problem| line.tooltip(tip(problem)))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::Room;

    #[test]
    fn the_frame_fits_the_window() {
        let usual = Room::new(1100., 720.);
        assert_eq!((usual.rail, usual.width, usual.height), (72., 1020., 704.));
        assert!(!usual.small() && !usual.wide() && !usual.low());
        let smallest = Room::new(800., 560.);
        assert!(smallest.small() && smallest.low());
        assert!(Room::new(1400., 850.).wide());
    }
}
