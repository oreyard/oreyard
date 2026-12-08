//! The live server console: thousands of lines, only the visible ones drawn.

use std::collections::VecDeque;
use std::ops::Range;

use gpui::{Context, SharedString, UniformListScrollHandle, Window, div, prelude::*, uniform_list};

use crate::Theme;

/// Console output. Keeps the newest `max_lines` lines and forgets older ones, so memory
/// stays flat however long the server runs.
///
/// It follows new output like a terminal, but only while you're at the bottom: scroll up to
/// read something and it stays put.
pub struct Console {
    lines: VecDeque<SharedString>,
    max_lines: usize,
    scroll: UniformListScrollHandle,
}

impl Console {
    pub fn new(max_lines: usize) -> Console {
        Console {
            lines: VecDeque::with_capacity(max_lines),
            max_lines,
            scroll: UniformListScrollHandle::new(),
        }
    }

    /// Adds lines at the bottom. Adding a batch at once redraws once, not once per line.
    pub fn push_lines<L: Into<SharedString>>(
        &mut self,
        lines: impl IntoIterator<Item = L>,
        cx: &mut Context<Console>,
    ) {
        // `None` means everything fits on screen, so there's nothing to scroll yet.
        let follow = self.scroll.is_scrolled_to_end().unwrap_or(true);
        for line in lines {
            if self.lines.len() == self.max_lines {
                self.lines.pop_front();
            }
            self.lines.push_back(line.into());
        }
        if follow {
            self.scroll.scroll_to_bottom();
        }
        // Tells GPUI this view changed and must be drawn again.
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

// `Render`: the console is a view with state (its lines), drawn again after `cx.notify()`.
impl Render for Console {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Console>) -> impl IntoElement {
        let theme = Theme::of(cx);
        div()
            .size_full()
            .p_2()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .font_family(theme.mono_font.clone())
            .text_xs()
            .text_color(theme.text)
            .child(
                // A list whose rows are all the same height. GPUI only builds the rows that
                // are visible, so 5,000 lines cost about as much as 40.
                uniform_list(
                    "console-lines",
                    self.lines.len(),
                    cx.processor(|console, visible: Range<usize>, _window, _cx| {
                        visible
                            .map(|ix| div().whitespace_nowrap().child(console.lines[ix].clone()))
                            .collect::<Vec<_>>()
                    }),
                )
                .track_scroll(&self.scroll)
                .size_full(),
            )
    }
}
