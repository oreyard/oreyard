use std::time::Duration;

use gpui::{
    Animation, AnimationElement, AnimationExt, ElementId, IntoElement, SharedString, Styled,
    ease_out_quint,
};

/// How long new content takes to come in: quick enough to feel instant, slow enough that the
/// eye sees one thing change into another instead of a jump.
const FADE_FOR: Duration = Duration::from_millis(220);

/// Fades `element` in whenever `key` is new: when it first shows, and each time the key
/// changes (say from "Off" to "Starting"). Redraws with the same key don't fade, so a number
/// that ticks along stays still. Skipped when the system asks for less motion.
///
/// The key names what the content means, not its exact text: "Performance-Smooth", not
/// "Performance-Smooth-No lag since it started".
pub fn fade<E: IntoElement + Styled + 'static>(
    key: impl Into<SharedString>,
    element: E,
) -> AnimationElement<E> {
    element.with_animation(
        ElementId::Name(key.into()),
        Animation::new(FADE_FOR).with_easing(ease_out_quint()),
        |element, progress| element.opacity(progress),
    )
}
