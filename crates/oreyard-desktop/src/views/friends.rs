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
        return div();
    };
    // The typed name stays in the box until that friend is on the list, so a typo can be
    // fixed instead of typed again. (Done first: the box can't change while the list below is
    // being read.)
    let typed = shell.friend_name.read(cx).text().trim().to_string();
    let added = !typed.is_empty()
        && shell.servers.read(cx).entry(&name).is_some_and(|entry| {
            entry
                .friends
                .iter()
                .any(|friend| friend.name.eq_ignore_ascii_case(&typed))
        });
    if added {
        shell
            .friend_name
            .update(cx, |input, cx| input.set_text(String::new(), cx));
    }

    let servers = shell.servers.read(cx);
    let Some(entry) = servers.entry(&name) else {
        return div();
    };
    let now = time::now();
    let busy = entry.task.is_some();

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
                            servers.change_friends(&name, FriendChange::WhitelistOn, cx)
                        })
                    }),
            )
    });

    // Adding a friend: their exact Minecraft name, then Enter or the button.
    let add_input = shell.friend_name.clone();
    let add_from = shell.friend_name.clone();
    let add_row = div()
        .flex()
        .gap_2()
        .child(div().flex_1().child(add_input))
        .child(
            Button::new("add-friend", "Add friend")
                .primary()
                .icon(IconName::Plus)
                .disabled(busy)
                .on_click(cx.listener(move |shell, _event, _window, cx| {
                    let player = add_from.read(cx).text().to_string();
                    shell.add_friend(&player, cx);
                })),
        );

    let rows: Vec<AnyElement> = entry
        .friends
        .iter()
        .map(|friend| {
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
            div()
                .flex()
                .items_center()
                .gap_3()
                .py(px(10.))
                .border_t_1()
                .border_color(theme.surface_raised)
                .child(avatar(&player, 34., &theme))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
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
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .text_size(px(13.))
                        .text_color(theme.text_muted)
                        .child("Admin")
                        .child(
                            Switch::new(
                                SharedString::from(format!("admin-{player}")),
                                friend.admin,
                            )
                            .disabled(busy)
                            .on_toggle(
                                move |admin, _event, _window, cx| {
                                    let change =
                                        FriendChange::SetAdmin(admin_player.clone(), admin);
                                    servers.update(cx, |servers, cx| {
                                        servers.change_friends(&server, change, cx)
                                    })
                                },
                            ),
                        ),
                )
                .child(
                    Button::new(SharedString::from(format!("remove-{player}")), "Remove")
                        .small()
                        .disabled(busy)
                        .on_click(move |_event, _window, cx| {
                            let change = FriendChange::Remove(remove_player.clone());
                            servers_remove.update(cx, |servers, cx| {
                                servers.change_friends(&server_remove, change, cx)
                            })
                        }),
                )
                .into_any_element()
        })
        .collect();

    let count = entry.friends.len();
    let list = Card::new()
        .flex_1()
        .min_h_0()
        .child(
            div()
                .pb_3()
                .child(section_label(format!("On the list · {count}"), cx)),
        )
        .child(if rows.is_empty() {
            div()
                .py_3()
                .text_sm()
                .text_color(theme.text_muted)
                .child("Nobody yet. Add each friend's exact Minecraft name above.")
                .into_any_element()
        } else {
            div()
                .id("friend-rows")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .children(rows)
                .into_any_element()
        });

    let explain = |title: &'static str, text: &'static str| {
        Card::new()
            .gap_1()
            .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(theme.text_muted)
                    .child(text),
            )
    };

    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .gap_4()
        .children(warning)
        .child(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .gap_4()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap_4()
                        .child(add_row)
                        .child(list),
                )
                .when(!narrow, |row| {
                    row.child(
                        div()
                            .w(px(280.))
                            .flex_none()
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
                            )),
                    )
                }),
        )
}
