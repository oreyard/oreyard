//! The memory setting: how much of the PC's memory a server may use, shown as a part of all
//! of it, with ready-made sizes to pick.

use gpui::{Context, Div, FontWeight, div, prelude::*, px};
use oreyard_core::{MIN_MEMORY_MB, PcUsage, ProcessUsage, max_server_memory_mb, total_memory_mb};
use oreyard_ui::{Card, Icon, IconName, PortionSlider, Theme, status_dot};

use crate::servers::ServerEntry;
use crate::views::shell::Shell;
use crate::views::status;

const STEP_MB: u32 = 512;
/// When the PC's memory can't be found out.
const DEFAULT_TOTAL_MB: u32 = 16384;
/// What other programs use changes all the time; rounded to this, the bar stays still.
const OTHERS_STEP_MB: u32 = 256;
/// With less than this left for everything else, the PC may slow down.
const LOW_FREE_MB: u32 = 1024;
/// Ready-made sizes: the memory, for how many players, and that number at most.
const SIZES: [(u32, &str, usize); 4] = [
    (2048, "1–3 players", 3),
    (4096, "4–8 players", 8),
    (6144, "9–15 players", 15),
    (8192, "16+ players", usize::MAX),
];

/// The PC's memory, in three parts.
#[derive(Debug, PartialEq)]
struct Parts {
    total: u32,
    /// What everything else on the PC uses.
    others: u32,
    /// What's left when the server uses all it's given.
    free: u32,
}

impl Parts {
    /// `server`: what the server uses right now, which isn't "others".
    fn new(pc: Option<PcUsage>, server: Option<ProcessUsage>, given: u32) -> Parts {
        let (total, used) = match pc {
            Some(pc) => (pc.memory_total_mb, pc.memory_used_mb),
            None => (total_memory_mb().unwrap_or(DEFAULT_TOTAL_MB), 0),
        };
        let total = total.max(1);
        let others = used.saturating_sub(server.map_or(0, |server| server.memory_mb));
        let others = (others + OTHERS_STEP_MB / 2) / OTHERS_STEP_MB * OTHERS_STEP_MB;
        let others = others.min(total);
        Parts {
            total,
            others,
            free: total.saturating_sub(others + given),
        }
    }

    fn share(&self, mb: u32) -> f32 {
        mb as f32 / self.total as f32
    }

    /// The memory a share of the bar stands for, in whole steps and no more than `most`.
    fn memory(&self, share: f32, most: u32) -> u32 {
        let steps = (share * self.total as f32 / STEP_MB as f32).round() as u32;
        (steps * STEP_MB).clamp(MIN_MEMORY_MB, most.max(MIN_MEMORY_MB))
    }
}

/// The most a server can be given here: half of the PC, in whole steps.
fn most_memory() -> u32 {
    let most = max_server_memory_mb().unwrap_or(DEFAULT_TOTAL_MB / 2);
    (most / STEP_MB * STEP_MB).max(MIN_MEMORY_MB)
}

/// The size that suits a server with this many friends, out of the ones this PC has room for.
fn recommended(friends: usize, most: u32) -> Option<u32> {
    let fits = || SIZES.iter().filter(|(size, ..)| *size <= most);
    fits()
        .find(|(_, _, players)| friends <= *players)
        .or(fits().next_back())
        .map(|(size, ..)| *size)
}

/// What's in the card, under its heading.
pub fn render(
    card: Card,
    entry: &ServerEntry,
    pc: Option<PcUsage>,
    theme: &Theme,
    cx: &Context<Shell>,
) -> Card {
    let given = entry.server.config.memory_mb;
    let most = most_memory();
    let parts = Parts::new(pc, entry.usage.back().copied().flatten(), given);
    let shell = cx.entity().downgrade();

    let label = |text: String| {
        div()
            .text_size(px(13.))
            .text_color(theme.muted_foreground)
            .child(text)
    };
    let with_dot = |dot, label: Div| {
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(status_dot(dot))
            .child(label)
    };
    let legend = div()
        .flex()
        .flex_wrap()
        .justify_between()
        .gap_x_4()
        .gap_y_1()
        .when(pc.is_some(), |legend| {
            legend.child(with_dot(
                theme.muted_foreground,
                label(format!("Your other apps {}", status::memory(parts.others))),
            ))
        })
        .child(with_dot(
            theme.primary,
            label(format!(
                "{} {}",
                entry.server.title(),
                status::memory(given)
            ))
            .text_color(theme.primary_hover),
        ))
        .child(
            label(format!("Free {}", status::memory(parts.free)))
                .when(parts.free < LOW_FREE_MB, |free| free.text_color(theme.busy)),
        );
    let bar = PortionSlider::new("memory", parts.share(parts.others), parts.share(given))
        .on_change({
            let shell = shell.clone();
            move |share, _window, cx| {
                let memory = parts.memory(share, most);
                if memory != given {
                    let _ = shell.update(cx, |shell, cx| shell.set_memory(memory, cx));
                }
            }
        });
    let best = recommended(entry.friends.len(), most);
    let sizes = SIZES
        .into_iter()
        .filter(|(size, ..)| *size <= most)
        .map(|(size, players, _)| {
            let shell = shell.clone();
            size_card(size, players, size == given, best == Some(size), theme).on_click(
                move |_event, _window, cx| {
                    let _ = shell.update(cx, |shell, cx| shell.set_memory(size, cx));
                },
            )
        });
    card.child(div().flex().flex_col().gap_3().child(bar).child(legend))
        .child(div().flex().flex_wrap().gap_3().children(sizes))
}

/// One size to pick; the one that suits this server best has a star.
fn size_card(
    size: u32,
    players: &'static str,
    picked: bool,
    best: bool,
    theme: &Theme,
) -> gpui::Stateful<Div> {
    let hover = theme.secondary;
    div()
        .id(("memory-size", size))
        .flex_grow(1.)
        .flex_basis(px(150.))
        .flex()
        .flex_col()
        .gap_1()
        .px_4()
        .py(px(14.))
        .rounded(theme.radius)
        .border_2()
        .border_color(if picked { theme.primary } else { theme.border })
        .when(picked, |card| card.bg(theme.secondary))
        .when(!picked, |card| {
            card.cursor_pointer().hover(move |card| card.bg(hover))
        })
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(20.))
                        .font_weight(FontWeight::BOLD)
                        .child(status::memory(size)),
                )
                .when(best, |row| {
                    row.child(Icon::new(IconName::Star).size(px(18.)).color(theme.busy))
                }),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .text_size(px(13.))
                .text_color(theme.muted_foreground)
                .child(
                    Icon::new(IconName::Person)
                        .size(px(16.))
                        .color(theme.muted_foreground),
                )
                .child(players),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pc(used: u32, total: u32) -> Option<PcUsage> {
        Some(PcUsage {
            cpu: 0.,
            memory_used_mb: used,
            memory_total_mb: total,
            disk_read: 0.,
            disk_write: 0.,
        })
    }

    #[test]
    fn the_pc_in_three_parts() {
        // The server's own 3 GB aren't "other apps", and those are rounded.
        let server = Some(ProcessUsage {
            cpu: 0.,
            memory_mb: 3072,
        });
        let parts = Parts::new(pc(11_300, 16_384), server, 4096);
        assert_eq!((parts.others, parts.free), (8192, 4096));
        // Given more than there's room for: nothing is left.
        assert_eq!(Parts::new(pc(15_000, 16_384), None, 4096).free, 0);
    }

    #[test]
    fn memory_goes_in_steps() {
        let parts = Parts::new(pc(8192, 16_384), None, 2048);
        assert_eq!(parts.memory(0.13, 8192), 2048);
        assert_eq!(parts.memory(0., 8192), MIN_MEMORY_MB);
        assert_eq!(parts.memory(0.5, 7680), 7680);
    }

    #[test]
    fn the_size_for_the_number_of_friends() {
        assert_eq!(recommended(1, 8192), Some(2048));
        assert_eq!(recommended(4, 8192), Some(4096));
        assert_eq!(recommended(30, 8192), Some(8192));
        // A small PC: the biggest it has room for.
        assert_eq!(recommended(30, 4096), Some(4096));
        assert_eq!(recommended(1, 1024), None);
    }
}
