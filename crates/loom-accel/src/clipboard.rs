//! Bounded Wayland clipboard history backed by `wl-paste` / `wl-copy`.

use std::collections::VecDeque;
use std::process::Command;

/// Maximum clipboard text snippets kept in memory.
pub const MAX_CLIPBOARD_ENTRIES: usize = 50;

/// Single clipboard text entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardItem {
    /// Copied UTF-8 text payload.
    pub text: String,
    /// Compact single-line display preview.
    pub preview: String,
}

/// Deduplicated bounded clipboard history.
#[derive(Debug, Default, Clone)]
pub struct ClipboardHistory {
    entries: VecDeque<ClipboardItem>,
}

impl ClipboardHistory {
    /// Creates an empty clipboard history store.
    #[must_use]
    pub fn new() -> Self {
        Self {
            entries: VecDeque::with_capacity(MAX_CLIPBOARD_ENTRIES),
        }
    }

    /// Inserts a newly observed clipboard text snippet, moving duplicates to the front.
    pub fn record(&mut self, text: String) {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return;
        }
        self.entries.retain(|item| item.text != text);
        while self.entries.len() >= MAX_CLIPBOARD_ENTRIES {
            self.entries.pop_back();
        }
        let preview = trimmed
            .lines()
            .next()
            .unwrap_or(trimmed)
            .chars()
            .take(80)
            .collect();
        self.entries.push_front(ClipboardItem { text, preview });
    }

    /// Returns stored entries ordered most recent first.
    #[must_use]
    pub fn items(&self) -> Vec<ClipboardItem> {
        self.entries.iter().cloned().collect()
    }

    /// Copies the chosen snippet back into the Wayland clipboard via `wl-copy`.
    pub fn copy_to_clipboard(&mut self, text: &str) {
        self.record(text.to_owned());
        if let Ok(mut child) = Command::new("wl-copy")
            .stdin(std::process::Stdio::piped())
            .spawn()
        {
            if let Some(mut stdin) = child.stdin.take() {
                use std::io::Write;
                let _ = stdin.write_all(text.as_bytes());
            }
            let _ = child.wait();
        }
    }
}

/// Reads the current Wayland text clipboard via `wl-paste -n`.
pub async fn poll_current_clipboard() -> Option<String> {
    let out = tokio::process::Command::new("wl-paste")
        .args(["-n", "--type", "text/plain"])
        .output()
        .await
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8(out.stdout).ok()?;
    if text.trim().is_empty() {
        None
    } else {
        Some(text)
    }
}

#[cfg(test)]
mod tests {
    use super::{ClipboardHistory, MAX_CLIPBOARD_ENTRIES};

    #[test]
    fn deduplicates_and_caps_clipboard_history() {
        let mut hist = ClipboardHistory::new();
        for i in 0..80 {
            hist.record(format!("entry-{i}"));
        }
        assert_eq!(hist.items().len(), MAX_CLIPBOARD_ENTRIES);
        hist.record("entry-75".to_owned());
        assert_eq!(hist.items()[0].text, "entry-75");
        assert_eq!(hist.items().len(), MAX_CLIPBOARD_ENTRIES);
    }
}
