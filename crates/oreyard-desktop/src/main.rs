//! Oreyard Desktop. For now: the prototype that decides whether GPUI is good enough (the
//! "prototype gate" in the plan). One window with the four things the real app leans on
//! hardest: a console streaming thousands of lines, a text field, a progress bar, and a
//! tray icon that keeps the app alive when the window is closed.

mod tray;

use std::thread;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, Context, Entity, Focusable, FontWeight, QuitMode, Subscription, TitlebarOptions,
    Window, WindowBounds, WindowOptions, div, prelude::*, px, size,
};
use gpui_platform::application;
use oreyard_ui::{Button, Console, InputEvent, ProgressBar, TextInput, Theme};

use crate::tray::TrayAction;

/// The console keeps this many lines, as in the plan.
const MAX_LINES: usize = 5_000;
/// The fake download is this big, like a Paper server plus Java.
const DOWNLOAD_MB: f32 = 60.;

fn main() {
    // `Explicit`: closing the window doesn't quit; the tray icon brings it back. Only the
    // tray's Quit (or no tray at all, see below) ends the app.
    application()
        .with_quit_mode(QuitMode::Explicit)
        .run(|cx: &mut App| {
            oreyard_ui::init(cx);
            open_window(cx);

            // The tray runs on its own thread and talks to the app through a channel.
            let (sender, receiver) = async_channel::unbounded();
            let tray = tray::start(sender);
            if tray.is_none() {
                // No tray on this desktop: a closed window could never come back, so quit.
                cx.on_window_closed(|cx, _window| {
                    if cx.windows().is_empty() {
                        cx.quit();
                    }
                })
                .detach();
            }
            cx.spawn(async move |cx| {
                let _tray = tray; // Keeps the tray icon alive as long as the app runs.
                // `.await` sleeps without using the CPU until the tray sends something.
                while let Ok(action) = receiver.recv().await {
                    cx.update(|cx| match action {
                        TrayAction::Show => show_window(cx),
                        TrayAction::Quit => cx.quit(),
                    });
                }
            })
            .detach();
        });
}

fn open_window(cx: &mut App) {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(900.), px(640.)),
            cx,
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some("Oreyard".into()),
            ..Default::default()
        }),
        // On Linux this names the app to the desktop (taskbar icon, window rules).
        app_id: Some("oreyard-desktop".into()),
        window_min_size: Some(size(px(560.), px(420.))),
        ..Default::default()
    };
    let opened = cx.open_window(options, |window, cx| cx.new(|cx| Gate::new(window, cx)));
    if let Err(error) = opened {
        eprintln!("Couldn't open the window: {error}");
        cx.quit();
    }
}

/// Brings the window back, or opens a new one if it was closed.
fn show_window(cx: &mut App) {
    match cx.windows().first() {
        Some(window) => {
            let _ = window.update(cx, |_view, window, _cx| window.activate_window());
        }
        None => open_window(cx),
    }
    cx.activate(true);
}

/// The prototype's one screen.
struct Gate {
    console: Entity<Console>,
    input: Entity<TextInput>,
    /// Lines received since the start; the console keeps only the newest `MAX_LINES`.
    received: usize,
    /// When the current stream started, while it runs.
    streaming_since: Option<Instant>,
    /// How long the last stream of 5,000 lines took.
    last_stream: Option<Duration>,
    /// How far the fake download is, while it runs.
    download: Option<f32>,
    /// Listening to the text field. Dropping it would stop the listening.
    _input_events: Subscription,
}

impl Gate {
    fn new(window: &mut Window, cx: &mut Context<Gate>) -> Gate {
        let console = cx.new(|_cx| Console::new(MAX_LINES));
        let input = cx.new(|cx| TextInput::new("Type a server command and press Enter", cx));

        // When Enter is pressed in the field, show the command in the console.
        let input_events = cx.subscribe(&input, |gate, _input, event: &InputEvent, cx| {
            let InputEvent::Submit(command) = event;
            if command.trim().is_empty() {
                return;
            }
            let line = format!("> {command}");
            gate.received += 1;
            gate.console
                .update(cx, |console, cx| console.push_lines([line], cx));
        });
        window.focus(&input.focus_handle(cx), cx);

        let mut gate = Gate {
            console,
            input,
            received: 0,
            streaming_since: None,
            last_stream: None,
            download: None,
            _input_events: input_events,
        };
        // For measuring: `OREYARD_GATE_AUTO=1` starts both tests without clicking.
        if std::env::var_os("OREYARD_GATE_AUTO").is_some() {
            gate.stream(cx);
            gate.download(cx);
        }
        gate
    }

    /// Sends 5,000 lines at about 2,000 a second, much faster than a real server starts up.
    ///
    /// A plain thread makes the lines, as the core's output readers will; the window picks
    /// them up in batches, so it redraws once per batch instead of once per line.
    fn stream(&mut self, cx: &mut Context<Gate>) {
        if self.streaming_since.is_some() {
            return;
        }
        self.streaming_since = Some(Instant::now());
        let (sender, receiver) = async_channel::unbounded::<String>();
        thread::spawn(move || {
            for n in 1..=5_000 {
                if sender.send_blocking(fake_line(n)).is_err() {
                    return; // The window is gone.
                }
                if n % 20 == 0 {
                    thread::sleep(Duration::from_millis(10));
                }
            }
        });
        cx.spawn(async move |gate, cx| {
            while let Ok(first) = receiver.recv().await {
                let mut batch = vec![first];
                while let Ok(line) = receiver.try_recv() {
                    batch.push(line);
                }
                let updated = gate.update(cx, |gate, cx| {
                    gate.received += batch.len();
                    gate.console
                        .update(cx, |console, cx| console.push_lines(batch, cx));
                    cx.notify();
                });
                if updated.is_err() {
                    return; // The window was closed.
                }
            }
            let _ = gate.update(cx, |gate, cx| {
                gate.last_stream = gate.streaming_since.take().map(|start| start.elapsed());
                if let Some(took) = gate.last_stream {
                    println!("streamed {} lines in {:.2} s", gate.received, took.as_secs_f32());
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Fills the progress bar over 6 seconds, redrawing 30 times a second.
    fn download(&mut self, cx: &mut Context<Gate>) {
        if self.download.is_some() {
            return;
        }
        self.download = Some(0.);
        cx.spawn(async move |gate, cx| {
            let start = Instant::now();
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(33))
                    .await;
                let fraction = start.elapsed().as_secs_f32() / 6.;
                let done = fraction >= 1.;
                let updated = gate.update(cx, |gate, cx| {
                    gate.download = (!done).then_some(fraction);
                    cx.notify();
                });
                if done || updated.is_err() {
                    return;
                }
            }
        })
        .detach();
    }
}

/// A line that looks like real server output.
fn fake_line(n: usize) -> String {
    let message = match n % 7 {
        0 => "Preparing spawn area: 42%".to_string(),
        1 => format!("Loaded {n} recipes"),
        2 => "Steve joined the game".to_string(),
        3 => "<Steve> has anyone seen my diamonds?".to_string(),
        4 => format!("Saved chunk region r.{}.{}.mca", n % 13, n % 5),
        5 => {
            "Can't keep up! Is the server overloaded? Running 2034ms or 40 ticks behind".to_string()
        }
        _ => "Time elapsed: 312 ms".to_string(),
    };
    format!(
        "[12:{:02}:{:02} INFO]: {message}  (line {n})",
        n / 60 % 60,
        n % 60
    )
}

impl Render for Gate {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Gate>) -> impl IntoElement {
        let theme = Theme::of(cx).clone();
        let kept = self.console.read(cx).len();
        let streaming = self.streaming_since.is_some();

        let stream_status = match (self.streaming_since, self.last_stream) {
            (Some(start), _) => format!("streaming… {:.1} s", start.elapsed().as_secs_f32()),
            (None, Some(took)) => format!("5,000 lines took {:.1} s", took.as_secs_f32()),
            (None, None) => String::new(),
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .bg(theme.background)
            .text_color(theme.text)
            .font_family(theme.font.clone())
            .child(
                div()
                    .text_xl()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Oreyard prototype"),
            )
            .child(div().text_sm().text_color(theme.text_muted).child(
                "GPUI gate: a streaming console, a text field, a progress bar and a tray icon. \
                 Close the window: the tray icon brings it back.",
            ))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        Button::new("stream", "Stream 5,000 lines")
                            .primary()
                            .disabled(streaming)
                            .on_click(cx.listener(|gate, _event, _window, cx| gate.stream(cx))),
                    )
                    .child(
                        Button::new("download", "Fake download")
                            .disabled(self.download.is_some())
                            .on_click(cx.listener(|gate, _event, _window, cx| gate.download(cx))),
                    ),
            )
            .children(self.download.map(|fraction| {
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().text_sm().child(format!(
                        "Downloading the server… {:.0} MB of {DOWNLOAD_MB:.0} MB",
                        fraction * DOWNLOAD_MB
                    )))
                    .child(ProgressBar::new(fraction))
            }))
            .child(div().text_xs().text_color(theme.text_muted).child(format!(
                "Lines received: {}   kept: {kept}   {stream_status}",
                self.received
            )))
            // `flex_1` takes the space left over; `min_h(0)` lets it shrink below its content,
            // so the console scrolls instead of pushing the field off the window.
            .child(div().flex_1().min_h(px(0.)).child(self.console.clone()))
            .child(self.input.clone())
    }
}
