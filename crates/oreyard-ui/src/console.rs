//! The live server console: thousands of lines, only the visible ones drawn.

use std::collections::VecDeque;

use gpui::{
    Context, Div, FollowMode, FontWeight, Hsla, ListAlignment, ListState, SharedString, Window,
    div, list, prelude::*, px, transparent_black,
};

use crate::{Button, Icon, IconName, Theme, blend, fade};

/// How wide the times are: eight letters.
const TIMES: f32 = 64.;
/// The soft edges where lines scroll out of sight.
const SOFT: f32 = 16.;
/// How much beyond the edges is kept ready, for scrolling.
const READY: f32 = 400.;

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
            Tone::Normal | Tone::Command => theme.foreground,
            // A little brighter than the times before it.
            Tone::Muted => blend(theme.muted_foreground, theme.foreground, 0.35),
            Tone::Good => theme.live,
            Tone::Warn => theme.busy,
            Tone::Bad => theme.danger,
        }
    }

    /// Behind the line: what went wrong and what you typed are easy to find again.
    fn background(self, theme: &Theme) -> Hsla {
        match self {
            Tone::Warn => theme.busy.opacity(0.08),
            Tone::Bad => theme.danger.opacity(0.08),
            Tone::Command => theme.hover,
            Tone::Normal | Tone::Muted | Tone::Good => transparent_black(),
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
    /// Where it's scrolled to, and how high each line is (a long one wraps).
    list: ListState,
    /// There are new lines below, out of sight.
    new_below: bool,
}

impl Console {
    pub fn new(max_lines: usize) -> Console {
        let list = ListState::new(0, ListAlignment::Top, px(READY));
        list.set_follow_mode(FollowMode::Tail);
        Console {
            lines: VecDeque::with_capacity(max_lines),
            max_lines,
            list,
            new_below: false,
        }
    }

    /// Adds lines at the bottom. Adding a batch at once redraws once, not once per line.
    pub fn push_lines<L: Into<ConsoleLine>>(
        &mut self,
        lines: impl IntoIterator<Item = L>,
        cx: &mut Context<Console>,
    ) {
        let before = self.lines.len();
        self.lines.extend(lines.into_iter().map(Into::into));
        let added = self.lines.len() - before;
        let forgotten = self.lines.len().saturating_sub(self.max_lines);
        self.lines.drain(..forgotten);
        // The list is told the same: so many more at the end, so many fewer at the start.
        self.list.splice(before..before, added);
        self.list.splice(0..forgotten, 0);
        self.new_below |= added > 0;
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

/// Draws one line: the time, then the text in its tone's colour. Lines without a time (what
/// you typed, the rest of an error) have their text in the same place.
fn console_row(line: &ConsoleLine, theme: &Theme) -> Div {
    let before = match (&line.time, line.tone) {
        (Some(time), _) => div().text_color(theme.muted_foreground).child(time.clone()),
        // What you typed has a mark instead.
        (None, Tone::Command) => div().flex().justify_end().pt(px(3.)).child(
            Icon::new(IconName::Right)
                .size(px(14.))
                .color(theme.muted_foreground),
        ),
        (None, _) => div(),
    };
    div()
        .w_full()
        .px_4()
        .py(px(1.))
        .flex()
        .gap_4()
        .bg(line.tone.background(theme))
        .child(before.w(px(TIMES)).flex_none())
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_color(line.tone.color(theme))
                .when(line.tone == Tone::Command, |text| {
                    text.font_weight(FontWeight::MEDIUM)
                })
                .child(line.text.clone()),
        )
}

// `Render`: the console is a view with state (its lines), drawn again after `cx.notify()`.
impl Render for Console {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Console>) -> impl IntoElement {
        let theme = *Theme::of(cx);
        let screen = div()
            .relative()
            .size_full()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.console);
        if self.lines.is_empty() {
            return screen
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_3()
                .text_color(theme.muted_foreground)
                .child(Icon::new(IconName::Terminal).size(px(24.)))
                .child("Nothing here yet");
        }
        if self.list.is_following_tail() {
            self.new_below = false;
        }
        // Only the lines in sight are built, so 5,000 cost about as much as 40.
        let rows = list(
            self.list.clone(),
            cx.processor(|console, index: usize, _window, cx| {
                let last = console.lines.len().saturating_sub(1);
                let Some(line) = console.lines.get(index) else {
                    return div().into_any_element();
                };
                div()
                    .w_full()
                    .when(index == 0, |row| row.pt(px(SOFT)))
                    .when(index == last, |row| row.pb(px(SOFT)))
                    .child(console_row(line, Theme::of(cx)))
                    .into_any_element()
            }),
        )
        .size_full();
        let jump = self.new_below.then(|| {
            fade(
                "new-lines",
                div()
                    .absolute()
                    .bottom_2()
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .font_family(theme.font)
                    .child(
                        div().rounded(theme.radius_inner).shadow_lg().child(
                            Button::new("new-lines", "New lines")
                                .icon(IconName::Down)
                                .small()
                                .on_click(cx.listener(|console, _event, _window, cx| {
                                    console.list.set_follow_mode(FollowMode::Tail);
                                    cx.notify();
                                })),
                        ),
                    ),
            )
        });
        screen
            .font_family(theme.mono_font)
            .text_size(px(13.))
            .line_height(px(20.))
            .child(div().size_full().fade_edges(px(SOFT), px(SOFT)).child(rows))
            .children(jump)
    }
}
