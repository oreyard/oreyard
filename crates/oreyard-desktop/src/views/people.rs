//! How a server is shown: its icon, or else the first letter of its title. (A player's
//! picture is `oreyard_ui::Avatar`.)

use gpui::{
    AnyElement, Div, FontWeight, ImageSource, Pixels, SharedString, div, img, prelude::*, px,
};
use oreyard_ui::{Avatar, Theme, tip};

use crate::servers::ServerEntry;

/// A row of faces; more than `most` become "+3" at the end.
pub fn faces(names: &[String], size: f32, most: usize, theme: &Theme) -> Option<Div> {
    let rest = names.len().saturating_sub(most);
    (!names.is_empty()).then(|| {
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .children(names.iter().take(most).map(|name| {
                div()
                    .id(SharedString::from(format!("face-{name}")))
                    .tooltip(tip(name.clone()))
                    .child(Avatar::new(name, size))
            }))
            .when(rest > 0, |faces| {
                faces.child(
                    div()
                        .pl_1()
                        .text_size(px(12.))
                        .text_color(theme.muted_foreground)
                        .child(format!("+{rest}")),
                )
            })
    })
}

/// Who a question would throw out: their faces, and "2 friends are playing". Nothing when
/// nobody is on.
pub fn who_is_playing(entries: &[&ServerEntry], owner: Option<&str>, theme: &Theme) -> Option<Div> {
    let on: Vec<String> = entries
        .iter()
        .flat_map(|entry| entry.activity.online())
        .map(|(name, _)| name)
        .collect();
    let friends = on
        .iter()
        .filter(|name| !owner.is_some_and(|owner| owner.eq_ignore_ascii_case(name)))
        .count();
    let words = match friends {
        0 => "You are playing".to_string(),
        1 => "1 friend is playing".to_string(),
        n => format!("{n} friends are playing"),
    };
    let faces = faces(&on, 24., 6, theme)?;
    Some(
        div()
            .flex()
            .items_center()
            .gap_3()
            .child(faces)
            .child(words),
    )
}

/// A server's picture: its icon, or else the first letter of its name in colour.
pub fn server_icon(entry: &ServerEntry, size: f32, radius: Pixels, theme: &Theme) -> AnyElement {
    let icon = entry.icon.clone().map(Into::into);
    picture(icon, entry.server.title(), size, radius, theme)
}

/// The same for anything with an icon or a name.
pub fn picture(
    icon: Option<ImageSource>,
    title: &str,
    size: f32,
    radius: Pixels,
    theme: &Theme,
) -> AnyElement {
    if let Some(icon) = icon {
        return img(icon)
            .size(px(size))
            .flex_none()
            .rounded(radius)
            .into_any_element();
    }
    let letter = title
        .chars()
        .next()
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_default();
    div()
        .size(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(radius)
        .bg(theme.secondary)
        .text_size(px(size * 0.42))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.primary)
        .child(letter)
        .into_any_element()
}
