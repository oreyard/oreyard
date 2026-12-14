//! Ready: the address to send to friends, and who can join. Everyone who can stands round the
//! fire.

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, FontWeight, SharedString, Window, div, prelude::*,
    px,
};
use oreyard_core::{DEFAULT_PORT, FriendChange, with_port};
use oreyard_ui::{
    Avatar, Button, Icon, IconName, Theme, fade, focus_ring, section_label, status_dot, tip,
};

use super::Setup;
use super::scene::Space;
use crate::views::Page;
use crate::views::land::TALL;
use crate::views::shell::Copied;

/// From the grass up to over your name.
const YOU: f32 = TALL + 6. + 24.;
/// How wide the card with who can join gets.
const CARD: f32 = 800.;

/// A friend who can join.
pub(super) struct Invited {
    pub(super) name: String,
    /// On their way onto the list: the world hasn't said yes yet.
    pub(super) adding: bool,
}

impl Setup {
    /// The friends who can join, you left out.
    pub(super) fn invited(&self, cx: &App) -> Vec<Invited> {
        let servers = self.servers.read(cx);
        let owner = servers.owner().unwrap_or_default();
        let entry = self.server.as_deref().and_then(|name| servers.entry(name));
        let Some(entry) = entry else {
            return Vec::new();
        };
        let friends = entry
            .friends
            .iter()
            .filter(|friend| !friend.name.eq_ignore_ascii_case(owner))
            .map(|friend| (friend.name.clone(), false));
        let adding = entry.adding.iter().map(|name| (name.clone(), true));
        friends
            .chain(adding)
            .map(|(name, adding)| Invited { name, adding })
            .collect()
    }

    pub(super) fn ready(
        &self,
        space: &Space,
        window: &Window,
        cx: &mut Context<Setup>,
    ) -> AnyElement {
        let sky = Theme::of(cx).sky;
        let small = space.small();
        let side = space.side();
        let (size, line) = if small { (24., 32.) } else { (40., 48.) };
        let name = self.server.clone().unwrap_or_default();
        div()
            .absolute()
            .inset_0()
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(self.sky(space) - YOU))
                    .px(px(side))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_4()
                    .child(
                        div()
                            .max_w_full()
                            .truncate()
                            .text_size(px(size))
                            .line_height(px(line))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(sky.foreground)
                            .child(format!("{} is ready", self.title)),
                    )
                    .child(self.way_in(&name, cx))
                    .child(div().h(px(36.)).children(self.reach_further(&name, cx))),
            )
            .child(
                div()
                    .absolute()
                    .bottom(px(side))
                    .left(px(side))
                    .right(px(side))
                    .flex()
                    .justify_center()
                    .child(self.who_can_join(&name, window, cx)),
            )
            .into_any_element()
    }

    /// The address, how far it reaches, and Copy.
    fn way_in(&self, name: &str, cx: &mut Context<Setup>) -> impl IntoElement + use<> {
        let theme = *Theme::of(cx);
        let sky = theme.sky;
        let servers = self.servers.read(cx);
        let entry = servers.entry(name);
        let address = entry
            .and_then(|entry| servers.invite_address(entry))
            .unwrap_or_else(|| {
                let port = entry.map_or(DEFAULT_PORT, |entry| entry.port());
                with_port("localhost", port)
            });
        let anywhere = entry.is_some_and(|entry| servers.internet_address(entry).is_some());
        let invite = entry
            .and_then(|entry| servers.invite_for(entry))
            .map(|message| {
                let invited = self.copied == Some(Copied::Invite);
                let button = Button::new("invite", if invited { "Copied" } else { "Invite" })
                    .large()
                    .on_sky(sky)
                    .icon(if invited {
                        IconName::Check
                    } else {
                        IconName::People
                    })
                    .on_click(cx.listener(move |setup, _: &ClickEvent, _, cx| {
                        setup.copy(message.clone(), Copied::Invite, cx);
                    }));
                div().w(px(112.)).flex_none().child(button.full_width())
            });
        let (icon, reach) = match anywhere {
            true => (IconName::Globe, "From anywhere"),
            false => (IconName::Wifi, "Your Wi\u{2011}Fi only"),
        };
        let copied = self.copied == Some(Copied::Address);
        let to_copy = address.clone();
        let copy = Button::new("copy", if copied { "Copied" } else { "Copy" })
            .primary()
            .large()
            .icon(if copied {
                IconName::Check
            } else {
                IconName::Copy
            })
            .on_click(cx.listener(move |setup, _: &ClickEvent, _, cx| {
                setup.copy(to_copy.clone(), Copied::Address, cx);
            }));
        div()
            .max_w_full()
            .py_3()
            .pl_5()
            .pr_4()
            .flex()
            .items_center()
            .gap_6()
            .rounded(theme.radius_panel)
            .border_1()
            .border_color(sky.line)
            .bg(sky.panel)
            .text_color(sky.foreground)
            .child(
                div()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .truncate()
                            .font_family(theme.mono_font)
                            .text_size(px(24.))
                            .line_height(px(32.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(address),
                    )
                    .child(fade(
                        format!("reach-{anywhere}"),
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.))
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(sky.muted)
                            .child(Icon::new(icon).size(px(12.)).color(sky.muted))
                            .child(reach),
                    )),
            )
            // The same width, whichever word is on it.
            .child(
                div()
                    .flex()
                    .flex_none()
                    .gap_2()
                    .child(div().w(px(112.)).flex_none().child(copy.full_width()))
                    .children(invite),
            )
    }

    /// Friends on other networks can't join yet: the button that changes that.
    fn reach_further(&self, name: &str, cx: &App) -> Option<Button> {
        let sky = Theme::of(cx).sky;
        let servers = self.servers.read(cx);
        if servers.internet.linked {
            return None;
        }
        let button = match servers.internet.linking.clone() {
            Some((url, _)) => Button::new("ready-approve-playit", "Approve on playit.gg")
                .on_click(move |_: &ClickEvent, _, cx| cx.open_url(&url)),
            None => {
                let (servers, name) = (self.servers.clone(), name.to_string());
                Button::new("ready-from-anywhere", "From anywhere").on_click(
                    move |_: &ClickEvent, _, cx| {
                        let url = servers.update(cx, |servers, cx| servers.link_playit(&name, cx));
                        if let Some(url) = url {
                            cx.open_url(&url);
                        }
                    },
                )
            }
        };
        Some(button.icon(IconName::Globe).on_sky(sky))
    }

    /// Everyone who can join, and a box to add more.
    fn who_can_join(
        &self,
        name: &str,
        window: &Window,
        cx: &mut Context<Setup>,
    ) -> impl IntoElement + use<> {
        let theme = *Theme::of(cx);
        let servers = self.servers.read(cx);
        let owner = servers.owner().map(str::to_string);
        let refused = servers
            .entry(name)
            .and_then(|entry| entry.message.clone())
            .filter(|message| !message.good);

        let you = owner.map(|owner| chip(&owner, "You", &theme));
        let friends = self.invited(cx).into_iter().map(|friend| {
            if friend.adding {
                let words = format!("{} · adding…", friend.name);
                return chip(&friend.name, &words, &theme).into_any_element();
            }
            let ring = focus_ring(&theme);
            let (bright, wash) = (theme.foreground, theme.hover);
            let (servers, server) = (self.servers.clone(), name.to_string());
            let player = friend.name.clone();
            let remove = div()
                .id(SharedString::from(format!("remove-{player}")))
                .size(px(24.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(6.))
                .text_color(theme.muted_foreground)
                .cursor_pointer()
                .tab_index(0)
                .focus_visible(move |style| style.shadow(ring))
                .hover(move |style| style.bg(wash).text_color(bright))
                .tooltip(tip(format!("Remove {player}")))
                .child(Icon::new(IconName::Cross).size(px(12.)))
                .on_click(move |_, _, cx| {
                    let change = FriendChange::Remove(player.clone());
                    servers.update(cx, |servers, cx| {
                        servers.change_friends(&server, change, cx);
                    });
                });
            chip(&friend.name, &friend.name, &theme)
                .pr(px(5.))
                .child(remove)
                .into_any_element()
        });
        let chips: Vec<AnyElement> = you
            .map(IntoElement::into_any_element)
            .into_iter()
            .chain(friends)
            .collect();

        let open = name.to_string();
        let focused = self.friend.read(cx).is_focused(window);
        let add = div()
            .w(px(240.))
            .h(px(36.))
            .pl_3()
            .pr(px(3.))
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .rounded(theme.radius_small)
            .border_1()
            .border_color(if focused { theme.ring } else { theme.input })
            .when(focused, |field| field.shadow(focus_ring(&theme)))
            .bg(theme.background)
            .child(div().flex_1().min_w_0().child(self.friend.clone()))
            .child(Button::new("add", "Add").small().on_click(cx.listener(
                |setup, _: &ClickEvent, _, cx| {
                    let friend = setup.friend.update(cx, |input, cx| input.take(cx));
                    if !setup.add_friend(&friend, cx) {
                        setup
                            .friend
                            .update(cx, |input, cx| input.set_text(friend, cx));
                    }
                },
            )));
        div()
            .w_full()
            .max_w(px(CARD))
            .px_5()
            .py_4()
            .flex()
            .items_center()
            .gap_6()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.card)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_4()
                            .child(section_label("Who can join", cx).flex_none())
                            .child(add)
                            .children(refused.map(|message| {
                                div()
                                    .min_w_0()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(status_dot(theme.danger))
                                    .child(div().min_w_0().truncate().child(message.text))
                            })),
                    )
                    .child(
                        div()
                            .id("who")
                            // Two lines of them; more can be scrolled.
                            .max_h(px(88.))
                            .m(px(-4.))
                            .p_1()
                            .overflow_y_scroll()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .children(chips),
                    ),
            )
            .child(
                Button::new("open", "Open my world")
                    .large()
                    .on_click(cx.listener(move |setup, _: &ClickEvent, _, cx| {
                        setup.close(Some((open.clone(), Page::Home)), cx);
                    })),
            )
    }
}

/// Somebody's face, and some words.
fn chip(player: &str, words: &str, theme: &Theme) -> Div {
    div()
        .h(px(36.))
        .pl(px(5.))
        .pr_3()
        .flex()
        .flex_none()
        .items_center()
        .gap_2()
        .rounded(theme.radius_small)
        .bg(theme.secondary)
        .child(Avatar::new(player, 26.))
        .child(words.to_string())
}
