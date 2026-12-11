//! How things move. Three springs for the whole app: a control follows the hand, a panel
//! glides, and something joyful overshoots a little. A spring that has arrived costs nothing.

use gpui::SpringConfig;

/// Switches and other things right under the finger.
pub const SNAP: SpringConfig = SpringConfig::new(500., 40., 1.);
/// The mark of what's picked, going from one to the next; panels changing size.
pub const GLIDE: SpringConfig = SpringConfig::new(380., 34., 1.);
/// A friend arriving. Goes 7 % too far and comes back: only for good news.
pub const POP: SpringConfig = SpringConfig::new(420., 26., 1.);

/// How near a spring must be to where it's going to count as there, in pixels.
pub const NEAR: f32 = 0.1;
