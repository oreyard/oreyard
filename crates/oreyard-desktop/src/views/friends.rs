//! The Friends tab: who may join (the whitelist), who's an admin, and who's playing.

use gpui::{AnyElement, Context, FontWeight, IntoElement, SharedString, div, prelude::*, px};
use oreyard_core::FriendChange;
use oreyard_ui::{Button, Card, IconName, Switch, Theme, section_label};

use crate::views::people::avatar;
use crate::views::shell::Shell;
use crate::views::time;

pub fn render(
    shell: &mut Shell,
    narrow: bool,
    cx: &mut Context<Shell>,
) -> impl IntoElement + use<> {
    let theme = Theme::of(cx).clone();
    let Some(name) = shell.selected_name(cx) else {
        return div().into_any_element();
    };
    let servers = shell.servers.read(cx);
    let Some(entry) = servers.entry(&name) else {
        return div().into_any_element();
    };
    let now = time::now();
    let busy = entry.task.is_some();
    let owner = servers.owner();
    let is_owner = |player: &str| owner.is_some_and(|owner| owner.eq_ignore_ascii_case(player));

    // Not on yet: anyone who has the address can walk in. Say so, with the fix right there.
    let warning = (!entry.whitelist_on).then(|| {
        let servers = shell.servers.clone();
        let name = name.clone();
        Card::new()
            .highlighted()
            .flex_row()
            .items_center()
            .gap_4()
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Anyone with the address can join right now"),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme.text_muted)
                            .child("Turn on the list and only the friends you add can get in."),
                    ),
            )
            .child(
                Button::new("whitelist-on", "Only let friends in")
                    .primary()
                    .disabled(busy)
                    .on_click(move |_event, _window, cx| {
                        servers.update(cx, |servers, cx| {
                            servers.change_friends(&name, FriendChange::WhitelistOn, cx);
                        })
                    }),
            )
    });

    // Adding a friend: their exact Minecraft name, then Enter or the button.
    let add_input = shell.friend_name.clone();
    let add_from = shell.friend_name.clone();
    let add_row = div()
        .flex()
        .gap(px(10.))
        .p_4()
        .child(div().flex_1().child(add_input))
        .child(
            Button::new("add-friend", "Add friend")
                .primary()
                .icon(IconName::Plus)
                .disabled(busy)
                .on_click(cx.listener(move |shell, _event, _window, cx| {
                    // Empties the box at once; the name only comes back if it was refused.
                    let player = add_from.update(cx, |input, cx| input.take(cx));
                    if !shell.add_friend(&player, cx) {
                        add_from.update(cx, |input, cx| input.set_text(player, cx));
                    }
                })),
        );

    // You first, then everyone else in the list's order.
    let mut friends: Vec<_> = entry.friends.iter().collect();
    friends.sort_by_key(|friend| !is_owner(&friend.name));
    let rows: Vec<AnyElement> = friends
        .into_iter()
        .map(|friend| {
            let you = is_owner(&friend.name);
            let player = friend.name.clone();
            let (line, playing) = if let Some(since) = entry
                .activity
                .online()
                .into_iter()
                .find(|(p, _)| p.eq_ignore_ascii_case(&player))
                .map(|(_, since)| since)
            {
                (
                    format!("Playing now · {}", time::playing_for(now - since)),
                    true,
                )
            } else if you {
                ("You · owner".to_string(), false)
            } else if let Some(record) = entry.activity.player(&player) {
                (time::last_played(record.last_seen, now), false)
            } else {
                ("Added · hasn't joined yet".to_string(), false)
            };
            let servers = shell.servers.clone();
            let servers_remove = shell.servers.clone();
            let server = name.clone();
            let server_remove = name.clone();
            let admin_player = player.clone();
            let remove_player = player.clone();
            let row = div()
                .flex()
                .items_center()
                .gap(px(14.))
                .px_4()
                .py(px(10.))
                .border_t_1()
                .border_color(theme.surface_raised)
                .child(avatar(&player, 36., &theme))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_size(px(15.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .truncate()
                                .child(player.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(13.))
                                .text_color(if playing {
                                    theme.success
                                } else {
                                    theme.text_muted
                                })
                                .child(line),
                        ),
                );
            // You're always on the list and always an admin: nothing to switch or remove.
            if you {
                return row
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(theme.text_muted)
                            .child("Always admin"),
                    )
                    .child(div().w(px(84.)).flex_none())
                    .into_any_element();
            }
            row.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_size(px(13.))
                    .text_color(theme.text_muted)
                    .child("Admin")
                    .child(
                        Switch::new(SharedString::from(format!("admin-{player}")), friend.admin)
                            .disabled(busy)
                            .on_toggle(move |admin, _event, _window, cx| {
                                let change = FriendChange::SetAdmin(admin_player.clone(), admin);
                                servers.update(cx, |servers, cx| {
                                    servers.change_friends(&server, change, cx);
                                })
                            }),
                    ),
            )
            .child(
                Button::new(SharedString::from(format!("remove-{player}")), "Remove")
                    .small()
                    .disabled(busy)
                    .on_click(move |_event, _window, cx| {
                        let change = FriendChange::Remove(remove_player.clone());
                        servers_remove.update(cx, |servers, cx| {
                            servers.change_friends(&server_remove, change, cx);
                        })
                    }),
            )
            .into_any_element()
        })
        .chain(entry.adding.iter().map(|player| adding_row(player, &theme)))
        .collect();

    // One card: the box to add someone on top, everyone on the list under it.
    let list = Card::new()
        .p_0()
        .overflow_hidden()
        .child(add_row)
        .child(if rows.is_empty() {
            div()
                .px_4()
                .py_3()
                .border_t_1()
                .border_color(theme.surface_raised)
                .text_sm()
                .text_color(theme.text_muted)
                .child("Nobody yet. Add each friend's exact Minecraft name above.")
                .into_any_element()
        } else {
            div().children(rows).into_any_element()
        });

    let explain = |title: &'static str, text: &'static str| {
        Card::new()
            .gap(px(10.))
            .child(section_label(title, cx))
            .child(div().text_sm().line_height(px(21.)).child(text))
    };

    let side = div()
        .flex()
        .flex_col()
        .gap_4()
        .child(explain(
            "Only friends on this list",
            "Anyone else who tries to join is turned away. Strangers can't get in, even with your address.",
        ))
        .child(explain(
            "Admins",
            "Can use commands in the game, like changing game mode or teleporting. Only pick friends you trust.",
        ));

    // Cards are as tall as what's in them; the page scrolls when they don't fit.
    div()
        .id("friends")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap_4()
        .children(warning)
        .child(if narrow {
            div().flex().flex_col().gap_4().child(list).child(side)
        } else {
            div()
                .flex()
                .items_start()
                .gap_4()
                .child(div().flex_1().min_w_0().child(list))
                .child(side.w(px(260.)).flex_none())
        })
        .into_any_element()
}

/// A friend on their way onto the list: there at once, faded, until the server confirms.
fn adding_row(player: &str, theme: &Theme) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(14.))
        .px_4()
        .py(px(10.))
        .border_t_1()
        .border_color(theme.surface_raised)
        .opacity(0.6)
        .child(avatar(player, 36., theme))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(px(15.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .truncate()
                        .child(player.to_string()),
                )
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(theme.text_muted)
                        .child("Adding…"),
                ),
        )
        .into_any_element()
}
