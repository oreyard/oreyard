//! What everything that can be clicked has in common: the hand, a push when it's pressed,
//! and a ring when the keyboard is on it.

use gpui::{App, BoxShadow, Div, KeyBinding, Stateful, actions, prelude::*, px};

use crate::Theme;

actions!(oreyard, [NextControl, PreviousControl]);

/// Tab and Shift+Tab go from one control to the next, all over the app.
pub(crate) fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("tab", NextControl, None),
        KeyBinding::new("shift-tab", PreviousControl, None),
    ]);
    cx.on_action(|_: &NextControl, cx| move_focus(true, cx));
    cx.on_action(|_: &PreviousControl, cx| move_focus(false, cx));
}

fn move_focus(next: bool, cx: &mut App) {
    // The window is busy with the key right now; it's free a moment later.
    cx.defer(move |cx| {
        // Some desktops don't say which window is in front; the app has only one.
        let windows = cx.windows();
        if let Some(window) = cx.active_window().or(windows.first().copied()) {
            let _ = window.update(cx, |_, window, cx| match next {
                true => window.focus_next(cx),
                false => window.focus_prev(cx),
            });
        }
    });
}

/// The ring around what the keyboard is on: a shadow, so nothing moves to make room for it.
/// Anything that scrolls or cuts off its edges must leave 4 pixels for it.
pub fn focus_ring(theme: &Theme) -> Vec<BoxShadow> {
    vec![BoxShadow::new(px(0.), px(0.), theme.ring).spread_radius(px(3.))]
}

pub(crate) trait Control: Sized {
    /// Makes it a thing to click.
    fn control(self, theme: &Theme) -> Self;
}

impl Control for Stateful<Div> {
    fn control(self, theme: &Theme) -> Self {
        let ring = focus_ring(theme);
        self.relative()
            .cursor_pointer()
            .tab_index(0)
            .focus_visible(move |style| style.shadow(ring))
            .active(|style| style.top(px(1.)))
    }
}
