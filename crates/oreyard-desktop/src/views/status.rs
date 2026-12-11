//! How each status is put into words and colours.

use gpui::{Div, Hsla, div, prelude::*, px};
use oreyard_core::ServerState;
use oreyard_ui::Theme;

use crate::servers::{ServerEntry, Status, Task};
use crate::views::time;

/// The short word for a status, and its colour.
pub fn label(status: &Status, theme: &Theme) -> (&'static str, Hsla) {
    match status {
        Status::Stopped | Status::Live(ServerState::Stopped) => ("Off", theme.muted_foreground),
        Status::RunningElsewhere { .. } | Status::Live(ServerState::Running) => ("On", theme.live),
        Status::Preparing(_) => ("Getting ready", theme.busy),
        Status::Live(ServerState::Starting) => ("Starting", theme.busy),
        Status::Live(ServerState::Stopping) => ("Stopping", theme.busy),
        Status::Live(ServerState::Crashed { .. }) => ("Stopped unexpectedly", theme.danger),
        Status::Failed(_) => ("Couldn't start", theme.danger),
    }
}

/// The word and colour for a server, counting what Oreyard is busy with.
pub fn entry_label(entry: &ServerEntry, theme: &Theme) -> (&'static str, Hsla) {
    match entry.task {
        Some(Task::BackingUp) if !entry.is_running() => ("Backing up", theme.busy),
        Some(Task::Restoring) => ("Putting the world back", theme.busy),
        Some(Task::Saving) if !entry.is_running() => ("Saving", theme.busy),
        _ => label(&entry.status, theme),
    }
}

/// "On for 1 h 20 min", for a world that's on and whose start Oreyard saw.
pub fn since(entry: &ServerEntry) -> Option<String> {
    let started = entry.activity.started().filter(|_| entry.is_up())?;
    Some(format!("On for {}", time::duration(time::now() - started)))
}

/// The dot before the word: a full one when something's going on, an empty one when it's off,
/// so the two can be told apart without colours too.
pub fn mark(entry: &ServerEntry, color: Hsla, off: Hsla) -> Div {
    let shows = entry.is_running() || is_problem(&entry.status);
    let dot = div().size(px(8.)).flex_none().rounded_full();
    match shows {
        true => dot.bg(color),
        false => dot.border_1().border_color(off),
    }
}

/// A sentence explaining the status, when there's more to say than its word.
pub fn detail(status: &Status) -> Option<String> {
    match status {
        Status::Preparing(message) => Some(message.clone()),
        Status::RunningElsewhere { pid } => Some(format!(
            "Started from a terminal (process {pid}): stop it there."
        )),
        Status::Live(ServerState::Crashed { code }) => Some(match code {
            Some(code) => format!("Stopped with an error (code {code})."),
            None => "Stopped with an error.".into(),
        }),
        Status::Failed(message) => Some(message.clone()),
        _ => None,
    }
}

/// Is the status bad news (shown in red)?
pub fn is_problem(status: &Status) -> bool {
    matches!(
        status,
        Status::Failed(_) | Status::Live(ServerState::Crashed { .. })
    )
}

/// 2048 → "2 GB", 1536 → "1.5 GB", 512 → "512 MB".
pub fn memory(mb: u32) -> String {
    if mb >= 1024 {
        let gb = mb as f32 / 1024.;
        if gb.fract() == 0. {
            format!("{gb:.0} GB")
        } else {
            format!("{gb:.1} GB")
        }
    } else {
        format!("{mb} MB")
    }
}

/// A file size in words: "182 MB", "1.4 GB", "830 KB".
pub fn size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let bytes = bytes as f64;
    if bytes >= KB * KB * KB {
        format!("{:.1} GB", bytes / (KB * KB * KB))
    } else if bytes >= KB * KB {
        format!("{:.0} MB", bytes / (KB * KB))
    } else {
        format!("{:.0} KB", (bytes / KB).max(1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::{memory, size};

    #[test]
    fn sizes_in_plain_words() {
        assert_eq!(size(182 * 1024 * 1024), "182 MB");
        assert_eq!(size(1_503_238_553), "1.4 GB");
        assert_eq!(size(284_672), "278 KB");
        assert_eq!(size(10), "1 KB");
    }

    #[test]
    fn memory_in_plain_words() {
        assert_eq!(memory(2048), "2 GB");
        assert_eq!(memory(1536), "1.5 GB");
        assert_eq!(memory(512), "512 MB");
    }
}
