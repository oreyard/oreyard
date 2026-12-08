//! How each status is put into words and colours.

use gpui::Hsla;
use oreyard_core::ServerState;
use oreyard_ui::Theme;

use crate::servers::Status;

/// The short word for a status, and its colour.
pub fn label(status: &Status, theme: &Theme) -> (&'static str, Hsla) {
    match status {
        Status::Stopped | Status::Live(ServerState::Stopped) => ("Stopped", theme.text_muted),
        Status::RunningElsewhere { .. } | Status::Live(ServerState::Running) => {
            ("Running", theme.success)
        }
        Status::Preparing(_) => ("Getting ready", theme.busy),
        Status::Live(ServerState::Starting) => ("Starting", theme.busy),
        Status::Live(ServerState::Stopping) => ("Stopping", theme.busy),
        Status::Live(ServerState::Crashed { .. }) => ("Stopped unexpectedly", theme.danger),
        Status::Failed(_) => ("Couldn't start", theme.danger),
    }
}

/// A sentence explaining the status, when there's more to say than its word.
pub fn detail(status: &Status) -> Option<String> {
    match status {
        Status::Preparing(message) => Some(message.clone()),
        Status::RunningElsewhere { pid } => Some(format!(
            "Started from a terminal (process {pid}). Stop it there with Ctrl+C."
        )),
        Status::Live(ServerState::Starting) => {
            Some("Loading the world. Friends can join once it says Running.".into())
        }
        Status::Live(ServerState::Crashed { code }) => Some(match code {
            Some(code) => format!(
                "It ended on its own with an error (exit code {code}). The Console tab shows why."
            ),
            None => "It ended on its own. The Console tab shows why.".into(),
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

#[cfg(test)]
mod tests {
    use super::memory;

    #[test]
    fn memory_in_plain_words() {
        assert_eq!(memory(2048), "2 GB");
        assert_eq!(memory(1536), "1.5 GB");
        assert_eq!(memory(512), "512 MB");
    }
}
