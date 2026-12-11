//! The themes, each as a small picture of Oreyard wearing it: your own world, with you and
//! your friends in it. Resting the mouse on one tries it on; clicking keeps it.

use std::mem;
use std::time::Duration;

use gpui::{
    AnyElement, BoxShadow, Context, Div, FontWeight, Hsla, SharedString, Task, Window, div,
    prelude::*, px,
};
use oreyard_ui::{Avatar, Icon, IconName, Segmented, Theme, ThemeId, fade, focus_ring, wear};

use crate::servers::ServerEntry;
use crate::views::land::{self, Scene};
use crate::views::people::server_icon;
use crate::views::settings::{self, Section};
use crate::views::shell::{Page, Shell};

const COLUMNS: usize = 3;
/// Between two pictures.
const GAP: f32 = 20.;
/// No wider than this, and this much lower than wide: like Oreyard's window.
const WIDEST: f32 = 400.;
const SHAPE: f32 = 0.58;

/// How long the mouse rests on a theme before it's tried on, and how long after it left the
/// old one comes back (long enough to get to the next one).
const TRY_AFTER: Duration = Duration::from_millis(250);
const BACK_AFTER: Duration = Duration::from_millis(150);

/// What the page remembers.
#[derive(Default)]
pub struct ThemePage {
    /// The land in each theme, as in `ThemeId::ALL`.
    lands: [Scene; ThemeId::ALL.len()],
    /// A theme that wasn't picked (yet) is on.
    trying: bool,
    /// The one the mouse is on.
    pointed: Option<ThemeId>,
    /// About to try one on, or to put the old one back. Dropping it stops that.
    waiting: Option<Task<()>>,
}

/// `width`: how much room there is.
pub fn render(shell: &mut Shell, width: f32, window: &Window, cx: &mut Context<Shell>) -> Div {
    let theme = *Theme::of(cx);
    let gap = if width < 600. { 16. } else { GAP };
    let columns = COLUMNS as f32;
    let wide = ((width - gap * (columns - 1.)) / columns)
        .floor()
        .min(WIDEST);
    let tiles: Vec<AnyElement> = ThemeId::ALL
        .into_iter()
        .enumerate()
        .map(|(index, id)| tile(shell, index, id, wide, window, cx))
        .collect();
    let servers = shell.servers.clone();
    let less = servers.read(cx).less_motion;
    let motion = Segmented::new("motion", ["Full", "Less"], Some(usize::from(less))).on_select(
        move |index, _event, _window, cx| {
            servers.update(cx, |servers, cx| servers.set_less_motion(index == 1, cx));
        },
    );
    div()
        .flex()
        .flex_col()
        .w(px(wide * columns + gap * (columns - 1.)))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_x(px(gap))
                .gap_y(px(16.))
                .children(tiles),
        )
        .child(
            div()
                .mt_5()
                .border_t_1()
                .border_color(theme.border)
                .child(settings::row("Motion", motion)),
        )
}

/// One theme: its picture, and its name.
fn tile(
    shell: &mut Shell,
    index: usize,
    id: ThemeId,
    width: f32,
    window: &Window,
    cx: &mut Context<Shell>,
) -> AnyElement {
    let theme = *Theme::of(cx);
    let picked = shell.servers.read(cx).theme == id;
    // A gap in the page's colour, and a ring around that, as around your worlds on the rail.
    let picked_ring = vec![
        BoxShadow::new(px(0.), px(0.), theme.foreground).spread_radius(px(4.)),
        BoxShadow::new(px(0.), px(0.), theme.background).spread_radius(px(2.)),
    ];
    let ring = match picked {
        // The keyboard's ring goes around the other two.
        true => {
            let around = BoxShadow::new(px(0.), px(0.), theme.ring).spread_radius(px(7.));
            [vec![around], picked_ring.clone()].concat()
        }
        false => focus_ring(&theme),
    };
    let bright = theme.ring;
    let picture = div()
        .id(id.id())
        .relative()
        .w(px(width))
        .h(px((width * SHAPE).round()))
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.border)
        .bg(id.theme().rail)
        .cursor_pointer()
        .tab_index(0)
        .active(|style| style.top(px(1.)))
        .when(picked, |tile| tile.shadow(picked_ring))
        .when(!picked, |tile| {
            tile.hover(move |style| style.border_color(bright))
        })
        .focus_visible(move |style| style.shadow(ring))
        .child(little_oreyard(shell, index, id, width, window, cx))
        .on_hover(cx.listener(move |shell, inside: &bool, _window, cx| {
            match inside {
                true => point_at(shell, Some(id), cx),
                // The next one may have heard of the mouse before this one did.
                false if shell.themes.pointed == Some(id) => point_at(shell, None, cx),
                false => {}
            }
        }))
        .on_click(cx.listener(move |shell, _event, _window, cx| pick(shell, id, cx)));
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(picture)
        .child(
            div()
                .id(SharedString::from(format!("{}-name", id.id())))
                .h(px(20.))
                .px(px(2.))
                .cursor_pointer()
                .on_click(cx.listener(move |shell, _event, _window, cx| pick(shell, id, cx)))
                .flex()
                .items_center()
                .justify_between()
                .font_weight(FontWeight::MEDIUM)
                .child(id.name())
                .when(picked, |name| {
                    name.child(fade(
                        format!("picked-{}", id.id()),
                        div().child(Icon::new(IconName::Check)),
                    ))
                }),
        )
        .into_any_element()
}

/// Oreyard's Home in this theme, everything in the same place as on the real one.
fn little_oreyard(
    shell: &mut Shell,
    index: usize,
    id: ThemeId,
    width: f32,
    window: &Window,
    cx: &mut Context<Shell>,
) -> Div {
    let wears = id.theme();
    let sky = wears.sky;
    // Without the line around it.
    let (width, height) = (width - 2., (width * SHAPE).round() - 2.);
    let big = width > 200.;
    let (rail, edge) = if big { (20., 4.) } else { (14., 3.) };
    let (panel_width, panel_height) = (width - rail - edge, height - 2. * edge);

    let entry = shell.selected_name(cx);
    let entry = entry.and_then(|name| shell.servers.read(cx).entry(&name));
    let wanted = land::small(id, entry, panel_width, panel_height, window.scale_factor());
    let mut scene = mem::take(&mut shell.themes.lands[index]);
    scene.want(wanted, move |shell| &mut shell.themes.lands[index], cx);
    let land = scene.draw(px(8.));
    let people = people(shell, &scene, if big { 32. } else { 16. }, window, cx);
    shell.themes.lands[index] = scene;

    // Words are only lines at this size.
    let words = |width: f32, height: f32, color: Hsla| {
        div()
            .w(px(width))
            .h(px(height))
            .flex_none()
            .rounded_full()
            .bg(color)
    };
    let unit = if big { 1. } else { 0.7 };
    let bar = div()
        .absolute()
        .top(px(6. * unit))
        .left(px(8. * unit))
        .right(px(6. * unit))
        .h(px(12. * unit))
        .flex()
        .items_center()
        .justify_between()
        .child(words(26. * unit, 3., sky.foreground))
        .child(
            div()
                .w(px(panel_width * 0.36))
                .h_full()
                .p(px(2. * unit))
                .rounded(px(4.))
                .border_1()
                .border_color(sky.line)
                .bg(sky.panel)
                .child(
                    div()
                        .w(px(22. * unit))
                        .h_full()
                        .rounded(px(2.))
                        .bg(sky.selected),
                ),
        )
        .child(
            div()
                .w(px(30. * unit))
                .h_full()
                .rounded(px(4.))
                .bg(wears.primary),
        );
    let headline = words(panel_width * 0.24, 5. * unit, sky.foreground)
        .absolute()
        .top(px(27. * unit))
        .left(px(8. * unit));
    let part = |index: usize| {
        div()
            .flex_1()
            .p(px(6. * unit))
            .flex()
            .flex_col()
            .gap(px(4. * unit))
            .when(index > 0, |part| {
                part.border_l_1().border_color(wears.border)
            })
            .child(words(18. * unit, 3., wears.foreground))
            .child(words(34. * unit, 3., wears.border))
            .child(words(28. * unit, 3., wears.border))
    };
    let shelf = div()
        .absolute()
        .left(px(8. * unit))
        .right(px(8. * unit))
        .bottom(px(8. * unit))
        .h(px(30. * unit))
        .overflow_hidden()
        .flex()
        .rounded(px(6.))
        .border_1()
        .border_color(wears.border)
        .bg(wears.card)
        .children((0..3).map(part));
    let panel = div()
        .absolute()
        .top(px(edge))
        .left(px(rail))
        .w(px(panel_width))
        .h(px(panel_height))
        .rounded(px(8.))
        .bg(wears.background)
        .children(land)
        .children(people)
        .child(bar)
        .child(headline)
        .child(shelf);

    let servers = shell.servers.read(cx);
    let icon = rail - 8.;
    let worlds = servers
        .entries
        .iter()
        .take(3)
        .map(|entry| server_icon(entry, icon, px(3.), &wears));
    let side = div()
        .absolute()
        .top_0()
        .bottom_0()
        .left_0()
        .w(px(rail))
        .py(px(edge + 4.))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(4.))
        .child(crate::logo::mark(icon))
        .children(worlds)
        .child(div().flex_1())
        .children(servers.owner().map(|owner| Avatar::new(owner, icon)));
    div().size_full().child(side).child(panel)
}

/// You by the fire, with up to two friends on the other side.
fn people(
    shell: &Shell,
    scene: &Scene,
    tall: f32,
    window: &Window,
    cx: &mut Context<Shell>,
) -> Vec<Div> {
    let Some(painted) = scene.painted() else {
        return Vec::new();
    };
    let servers = shell.servers.read(cx);
    let owner = servers.owner().map(str::to_string);
    let friends: Vec<String> = shell
        .selected_name(cx)
        .and_then(|name| servers.entry(&name))
        .map(|entry: &ServerEntry| {
            let names = entry.friends.iter().map(|friend| friend.name.clone());
            names
                .filter(|name| Some(name) != owner.as_ref())
                .take(2)
                .collect()
        })
        .unwrap_or_default();
    // How far from the fire, in people's widths; and on which side of them it is.
    let friends = friends.into_iter().zip([-1.6, -3.1]);
    let here = owner.into_iter().map(|you| (you, 1.6)).chain(friends);
    let wide = tall / 2.;
    here.map(|(name, far)| {
        let x = (painted.fire() + far * wide - wide / 2.).round();
        let top = painted.ground(x + wide / 2.) - tall;
        let lit = if far > 0. { -1 } else { 1 };
        div()
            .absolute()
            .left(px(x))
            .top(px(top))
            .child(land::little_person(&name, tall, lit, window, cx))
    })
    .collect()
}

fn pick(shell: &mut Shell, id: ThemeId, cx: &mut Context<Shell>) {
    shell.themes.waiting = None;
    shell.themes.trying = false;
    shell
        .servers
        .update(cx, |servers, cx| servers.set_theme(id, cx));
}

/// The mouse came to a theme, or left one.
fn point_at(shell: &mut Shell, at: Option<ThemeId>, cx: &mut Context<Shell>) {
    let wait = match at {
        Some(_) => TRY_AFTER,
        None => BACK_AFTER,
    };
    shell.themes.pointed = at;
    shell.themes.waiting = Some(cx.spawn(async move |shell, cx| {
        cx.background_executor().timer(wait).await;
        let _ = shell.update(cx, |shell, cx| {
            shell.themes.trying = at.is_some();
            wear(at.unwrap_or(shell.servers.read(cx).theme), cx);
        });
    }));
}

/// Puts the picked theme back on when the page with the pictures is closed while another one
/// is being tried on.
pub fn put_back_if_gone(shell: &mut Shell, cx: &mut Context<Shell>) {
    let open = shell.page == Page::Settings && shell.section == Section::Theme;
    if open || (!shell.themes.trying && shell.themes.waiting.is_none()) {
        return;
    }
    shell.themes.waiting = None;
    shell.themes.pointed = None;
    if mem::take(&mut shell.themes.trying) {
        let picked = shell.servers.read(cx).theme;
        // Not in the middle of drawing.
        cx.defer(move |cx| wear(picked, cx));
    }
}
