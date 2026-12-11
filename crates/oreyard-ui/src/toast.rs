//! A message that floats over the page for a moment: "Riya can join now."

use std::time::Duration;

use gpui::{
    Animation, AnimationExt, App, ElementId, SharedString, Window, div, ease_out_quint, prelude::*,
    px,
};

use crate::{Icon, IconName, Theme};

/// Good news has a green tick, bad news a red cross.
#[derive(IntoElement)]
pub struct Toast {
    text: SharedString,
    good: bool,
}

impl Toast {
    pub fn new(text: impl Into<SharedString>, good: bool) -> Toast {
        Toast {
            text: text.into(),
            good,
        }
    }
}

impl RenderOnce for Toast {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let (icon, color) = match self.good {
            true => (IconName::Check, theme.live),
            false => (IconName::Cross, theme.danger),
        };
        // Named after what it says, so that another message comes in again.
        let id = ElementId::from(SharedString::from(format!("toast-{}", self.text)));
        div()
            .max_w(px(520.))
            .min_h(px(44.))
            .px_4()
            .py(px(11.))
            .flex()
            .items_center()
            .gap_3()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .shadow_xl()
            .text_size(px(14.))
            .line_height(px(20.))
            .text_color(theme.foreground)
            .child(Icon::new(icon).color(color))
            .child(div().min_w_0().child(self.text))
            .with_animation(
                id,
                Animation::new(Duration::from_millis(200)).with_easing(ease_out_quint()),
                |toast, t| toast.opacity(t).mt(px(8. * (1. - t))),
            )
    }
}
