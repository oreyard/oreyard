//! The live server console: thousands of lines, only the visible ones drawn.

use std::collections::VecDeque;
use std::ops::Range;

use gpui::{
    App, Context, Hsla, ScrollWheelEvent, SharedString, UniformListScrollHandle, Window, div,
    prelude::*, px, uniform_list,
};

use crate::Theme;

/// What kind of line it is, which sets its colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// Something people said (chat): bright.
    Normal,
    /// Routine server messages: grey, so chat stands out.
    Muted,
    /// Good news, like a player joining.
    Good,
    /// A warning, like the server falling behind.
    Warn,
    /// An error.
    Bad,
    /// A command typed in Oreyard.
    Command,
}

impl Tone {
    pub fn color(self, theme: &Theme) -> Hsla {
        match self {
            Tone::Normal => theme.foreground,
            Tone::Muted => theme.muted_foreground,
            Tone::Good => theme.live,
            Tone::Warn => theme.busy,
            Tone::Bad => theme.danger,
            Tone::Command => theme.chart_2,
        }
    }
}

/// One line of console output: an optional time, the text, and its tone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConsoleLine {
    pub time: Option<SharedString>,
    pub text: SharedString,
    pub tone: Tone,
}

impl From<String> for ConsoleLine {
    fn from(text: String) -> ConsoleLine {
        ConsoleLine {
            time: None,
            text: text.into(),
            tone: Tone::Normal,
        }
    }
}

/// Console output. Keeps the newest `max_lines` lines and forgets older ones, so memory
/// stays flat however long the server runs.
///
/// It follows new output like a terminal, but only while you're at the bottom: scroll up to
/// read something and it stays put; scroll back down to the end and it follows again.
pub struct Console {
    lines: VecDeque<ConsoleLine>,
    max_lines: usize,
    scroll: UniformListScrollHandle,
    /// Keep showing the newest line? Kept here rather than worked out from the scroll position,
    /// because the same console can be drawn in places of different heights (a card on the
    /// Overview, the Console tab), and a window can be resized: "the bottom" moves, but the
    /// wish to follow doesn't.
    following: bool,
    /// The mouse wheel turned: check at the next draw whether it left the view at the end.
    recheck: bool,
    /// Shown while there are no lines yet.
    placeholder: SharedString,
}

impl Console {
    pub fn new(max_lines: usize) -> Console {
        Console {
            lines: VecDeque::with_capacity(max_lines),
            max_lines,
            scroll: UniformListScrollHandle::new(),
            following: true,
            recheck: false,
            placeholder: "Nothing here yet.".into(),
        }
    }

    /// The sentence shown while the console is empty.
    pub fn placeholder(mut self, text: impl Into<SharedString>) -> Console {
        self.placeholder = text.into();
        self
    }

    /// Is the view at the bottom?
    ///
    /// GPUI's own check compares exact positions, and a jump to the bottom can land a fraction
    /// of a pixel short. So this allows a few pixels, and counts a jump to the bottom that
    /// hasn't happened yet as being there.
    fn at_bottom(&self) -> bool {
        let state = self.scroll.0.borrow();
        if state.deferred_scroll_to_item.is_some() {
            return true;
        }
        let max = state.base_handle.max_offset().y;
        max <= px(0.) || -state.base_handle.offset().y >= max - px(4.)
    }

    /// Adds lines at the bottom. Adding a batch at once redraws once, not once per line.
    pub fn push_lines<L: Into<ConsoleLine>>(
        &mut self,
        lines: impl IntoIterator<Item = L>,
        cx: &mut Context<Console>,
    ) {
        for line in lines {
            if self.lines.len() == self.max_lines {
                self.lines.pop_front();
            }
            self.lines.push_back(line.into());
        }
        // Tells GPUI this view changed and must be drawn again; drawing scrolls to the new
        // lines if the console is following.
        cx.notify();
    }

    /// How many lines are kept right now.
    pub fn len(&self) -> usize {
        self.lines.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }
}

/// Draws one line: the time in faint grey, then the text in its tone's colour.
pub fn console_row(line: &ConsoleLine, cx: &App) -> impl IntoElement + use<> {
    let theme = Theme::of(cx);
    div()
        .flex()
        .gap_3()
        .whitespace_nowrap()
        .children(line.time.clone().map(|time| {
            div()
                .flex_none()
                .text_color(theme.muted_foreground)
                .child(time)
        }))
        .child(
            div()
                .text_color(line.tone.color(theme))
                .child(line.text.clone()),
        )
}

// `Render`: the console is a view with state (its lines), drawn again after `cx.notify()`.
impl Render for Console {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Console>) -> impl IntoElement {
        // The wheel moved the view since the last draw: follow again only if it's at the end.
        if self.recheck {
            self.recheck = false;
            self.following = self.at_bottom();
        }
        // Asks for the jump at the next layout, when the height of this place is known. Cheap:
        // it only sets a note for the list, and draws nothing extra.
        if self.following {
            self.scroll.scroll_to_bottom();
        }
        let theme = Theme::of(cx);
        if self.lines.is_empty() {
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .rounded(theme.radius)
                .border_1()
                .border_color(theme.border)
                .bg(theme.console)
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(self.placeholder.clone());
        }
        div()
            .size_full()
            .px_4()
            .py_3()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.console)
            .font_family(theme.mono_font)
            .text_size(px(13.))
            .line_height(px(20.))
            .child(
                // A list whose rows are all the same height. GPUI only builds the rows that
                // are visible, so 5,000 lines cost about as much as 40.
                uniform_list(
                    "console-lines",
                    self.lines.len(),
                    cx.processor(|console, visible: Range<usize>, _window, cx| {
                        visible
                            .map(|ix| console_row(&console.lines[ix], cx))
                            .collect::<Vec<_>>()
                    }),
                )
                .track_scroll(&self.scroll)
                .size_full(),
            )
            // The list scrolls itself; this only notes that the wheel moved, so the next draw
            // can tell whether the view was left at the end.
            .on_scroll_wheel(
                cx.listener(|console, _event: &ScrollWheelEvent, _window, cx| {
                    console.recheck = true;
                    cx.notify();
                }),
            )
    }
}
