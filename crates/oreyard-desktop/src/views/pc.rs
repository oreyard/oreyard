//! "This PC", opened from Home: the processors, the memory and the disk over the last five
//! minutes, the world's share over the whole PC's.

use gpui::{AnyElement, Context, Div, FontWeight, Hsla, KeyDownEvent, Window, div, prelude::*, px};
use oreyard_core::{PcUsage, ProcessUsage};
use oreyard_ui::{Button, IconName, Theme, dialog, hold_focus};

use crate::servers::SAMPLES_KEPT;
use crate::views::shell::{Page, Shell};
use crate::views::time;
use crate::views::usage_chart::{self, Line};

const WIDTH: f32 = 860.;
const CHART: f32 = 150.;
/// Less free memory than this on the PC shows in yellow: the game and the server may
/// start to stutter.
const LOW_MEMORY_MB: u32 = 1024;
const MB: f32 = 1024. * 1024.;

pub fn open(shell: &mut Shell, window: &mut Window, cx: &mut Context<Shell>) {
    shell.pc_open = true;
    shell.home_open = None;
    window.focus(&shell.dialog_focus, cx);
    cx.notify();
}

fn close(shell: &mut Shell, cx: &mut Context<Shell>) {
    shell.pc_open = false;
    cx.notify();
}

pub fn is_low_on_memory(pc: PcUsage) -> bool {
    free_mb(pc) < LOW_MEMORY_MB
}

fn free_mb(pc: PcUsage) -> u32 {
    pc.memory_total_mb.saturating_sub(pc.memory_used_mb)
}

/// A speed in words: "640 KB/s", "3.2 MB/s", "48 MB/s", "1.2 GB/s".
pub fn speed(bytes_per_sec: f32) -> String {
    let mb = bytes_per_sec / MB;
    match () {
        _ if mb < 1. => format!("{:.0} KB/s", bytes_per_sec / 1024.),
        _ if mb < 10. => format!("{mb:.1} MB/s"),
        _ if mb < 1000. => format!("{mb:.0} MB/s"),
        _ => format!("{:.1} GB/s", mb / 1024.),
    }
}

/// Megabytes as gigabytes with one decimal: "1.9 GB".
pub fn gb(mb: u32) -> String {
    format!("{:.1} GB", f64::from(mb) / 1024.)
}

/// The top of the disk chart: a round number of MB/s (1, 2, 5, 10, 20, 50, …) just above
/// the busiest moment, and never under 1 MB/s, so a quiet drive looks quiet.
fn disk_scale(busiest: f32) -> f32 {
    let mut top = 1.;
    for step in [2., 2.5, 2.].iter().cycle() {
        if top * MB >= busiest {
            return top * MB;
        }
        top *= step;
    }
    unreachable!("the steps go on until the busiest moment fits")
}

pub fn render(shell: &Shell, window: &Window, cx: &mut Context<Shell>) -> AnyElement {
    let theme = *Theme::of(cx);
    let servers = shell.servers.read(cx);
    let Some(entry) = shell
        .selected_name(cx)
        .and_then(|name| servers.entry(&name))
    else {
        return div().into_any_element();
    };
    let pc_usage = &servers.pc_usage;
    let server = entry.usage.back().copied().flatten();
    let pc = pc_usage.back().copied();
    // The whole PC's line, and the world's on top of it.
    let pc_line = |value: fn(&PcUsage) -> f32| Line {
        values: pc_usage.iter().map(|usage| Some(value(usage))).collect(),
        color: theme.chart_1,
        fill: theme.chart_1.opacity(0.10),
    };
    let world_line = |value: fn(&ProcessUsage) -> f32| Line {
        values: entry
            .usage
            .iter()
            .map(|usage| usage.as_ref().map(value))
            .collect(),
        color: theme.primary,
        fill: theme.primary.opacity(0.22),
    };
    let disk_line = |value: fn(&PcUsage) -> f32, color: Hsla| Line {
        values: pc_usage.iter().map(|usage| Some(value(usage))).collect(),
        color,
        fill: color.opacity(0.12),
    };
    let dash = || "–".to_string();
    let world_key = server.map(|_| (theme.primary, "Your world".to_string()));

    let cpu = column(
        "Processor",
        server
            .map(|server| server.cpu)
            .or(pc.map(|pc| pc.cpu))
            .map_or_else(dash, |cpu| format!("{cpu:.0}%")),
        [
            world_key.clone(),
            pc.map(|pc| (theme.chart_1, format!("This PC {:.0}%", pc.cpu))),
        ],
        "100%".into(),
        vec![pc_line(|pc| pc.cpu), world_line(|server| server.cpu)],
        100.,
        &theme,
    );
    let total = pc.map_or(1, |pc| pc.memory_total_mb);
    let memory = column(
        "Memory",
        server
            .map(|server| server.memory_mb)
            .or(pc.map(|pc| pc.memory_used_mb))
            .map_or_else(dash, gb),
        [
            world_key,
            pc.map(|pc| match is_low_on_memory(pc) {
                true => (theme.busy, format!("Only {} free", gb(free_mb(pc)))),
                false => (theme.chart_1, format!("This PC, {} free", gb(free_mb(pc)))),
            }),
        ],
        gb(total),
        vec![
            pc_line(|pc| pc.memory_used_mb as f32),
            world_line(|server| server.memory_mb as f32),
        ],
        total as f32,
        &theme,
    );
    let busiest = pc_usage
        .iter()
        .map(|usage| usage.disk_read.max(usage.disk_write))
        .fold(0., f32::max);
    let top = disk_scale(busiest);
    let disk = column(
        "Disk",
        pc.map_or_else(dash, |pc| speed(pc.disk_read + pc.disk_write)),
        [
            pc.map(|pc| (theme.chart_2, format!("Reading {}", speed(pc.disk_read)))),
            pc.map(|pc| (theme.chart_3, format!("Writing {}", speed(pc.disk_write)))),
        ],
        speed(top),
        vec![
            disk_line(|pc| pc.disk_read, theme.chart_2),
            disk_line(|pc| pc.disk_write, theme.chart_3),
        ],
        top,
        &theme,
    );

    let now = time::now();
    let slow = entry
        .last_lag
        .map(|lag| format!("Slow {}", time::ago_short(lag, now)));
    let body = div()
        .flex()
        .flex_col()
        .gap_5()
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .text_size(px(24.))
                        .line_height(px(32.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("This PC"),
                )
                .child(div().flex_1())
                .children(slow.map(|slow| div().text_color(theme.muted_foreground).child(slow)))
                .child(div().text_color(theme.muted_foreground).child("Last 5 min"))
                .child(
                    Button::only_icon("close-pc", IconName::Cross, "Close")
                        .ghost()
                        .on_click(cx.listener(|shell, _event, _window, cx| close(shell, cx))),
                ),
        )
        .child(
            div()
                .grid()
                .grid_cols(3)
                .gap_5()
                .child(cpu)
                .child(memory)
                .child(disk),
        )
        .child(
            div().flex().justify_end().child(
                Button::new("pc-logs", "Logs")
                    .icon(IconName::Terminal)
                    .on_click(cx.listener(|shell, _event, _window, cx| {
                        close(shell, cx);
                        shell.show(Page::Console, cx);
                    })),
            ),
        );
    let room: f32 = window.viewport_size().width.into();
    hold_focus(dialog(WIDTH.min(room - 48.), body, cx), &shell.dialog_focus)
        .on_key_down(cx.listener(|shell, event: &KeyDownEvent, _window, cx| {
            if event.keystroke.key == "escape" {
                close(shell, cx);
            }
        }))
        .into_any_element()
}

/// One of the three: what it is, how much now, which line is which, and the lines.
fn column(
    label: &'static str,
    value: String,
    keys: [Option<(Hsla, String)>; 2],
    top_label: String,
    lines: Vec<Line>,
    top: f32,
    theme: &Theme,
) -> Div {
    let key = |(color, text): (Hsla, String)| {
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(div().size(px(8.)).flex_none().rounded_full().bg(color))
            .child(div().min_w_0().truncate().child(text))
    };
    div()
        .min_w_0()
        .flex()
        .flex_col()
        .child(div().text_color(theme.muted_foreground).child(label))
        .child(
            div()
                .text_size(px(24.))
                .line_height(px(32.))
                .font_weight(FontWeight::SEMIBOLD)
                .truncate()
                .child(value),
        )
        .child(
            // Room for two, so that the three charts start at the same height.
            div()
                .h(px(40.))
                .mt_1()
                .text_size(px(12.))
                .line_height(px(20.))
                .text_color(theme.muted_foreground)
                .children(keys.into_iter().flatten().map(key)),
        )
        .child(
            div()
                .relative()
                .mt_3()
                .h(px(CHART))
                .rounded(theme.radius_small)
                .bg(theme.background)
                .overflow_hidden()
                .child(usage_chart::chart(lines, top, SAMPLES_KEPT, theme.border))
                .child(
                    div()
                        .absolute()
                        .top_2()
                        .left_2()
                        .text_size(px(12.))
                        .line_height(px(16.))
                        .text_color(theme.muted_foreground)
                        .child(top_label),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speeds_and_scales_read_naturally() {
        assert_eq!(speed(640. * 1024.), "640 KB/s");
        assert_eq!(speed(3.2 * MB), "3.2 MB/s");
        assert_eq!(speed(48. * MB), "48 MB/s");
        assert_eq!(disk_scale(0.), MB);
        assert_eq!(disk_scale(3. * MB), 5. * MB);
        assert_eq!(disk_scale(11. * MB), 20. * MB);
        assert_eq!(disk_scale(400. * MB), 500. * MB);
    }
}
