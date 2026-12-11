//! The word that shows when the mouse rests on something that has only a picture.

use gpui::{AnyView, App, Context, SharedString, Window, div, prelude::*, px};

use crate::Theme;

struct Tip(SharedString);

impl Render for Tip {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Tip>) -> impl IntoElement {
        let theme = Theme::of(cx);
        div()
            .px(px(10.))
            .py(px(6.))
            .rounded(theme.radius_inner)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .shadow_lg()
            .font_family(theme.font)
            .text_size(px(12.))
            .line_height(px(16.))
            .text_color(theme.foreground)
            .child(self.0.clone())
    }
}

/// For `.tooltip(…)`: `div().id("stop").tooltip(tip("Stop"))`.
pub fn tip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    move |_window, cx| cx.new(|_| Tip(text.clone())).into()
}
