//! XDG Desktop Portal `FileChooser` compatibility types and native file-picker state.

use std::path::PathBuf;

/// Mode used when `loom-files` runs as a system Open/Save file picker dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PickerMode {
    /// Normal standalone file explorer window.
    #[default]
    Explorer,
    /// Single-file open chooser (`OpenFile`).
    OpenFile,
    /// Multi-file open chooser (`OpenMultiple`).
    OpenMultiple,
    /// Save-file destination chooser (`SaveFile`).
    SaveFile,
    /// Folder chooser (`SelectDirectory`).
    SelectDirectory,
}

impl PickerMode {
    /// Parses a CLI `--picker` argument.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "open" | "open-file" => Some(Self::OpenFile),
            "open-multi" | "open-multiple" => Some(Self::OpenMultiple),
            "save" | "save-file" => Some(Self::SaveFile),
            "dir" | "directory" | "select-directory" => Some(Self::SelectDirectory),
            _ => None,
        }
    }

    /// Returns true when running as a portal chooser dialog.
    #[must_use]
    pub const fn is_picker(self) -> bool {
        !matches!(self, Self::Explorer)
    }

    /// Human-readable title displayed in the picker header bar.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Explorer => "Loom Files",
            Self::OpenFile => "Open File",
            Self::OpenMultiple => "Open Files",
            Self::SaveFile => "Save File",
            Self::SelectDirectory => "Select Folder",
        }
    }
}

/// Selection outcome returned by a picker session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickerResult {
    /// Selected absolute paths (`empty` when cancelled).
    pub uris: Vec<PathBuf>,
    /// True if user cancelled.
    pub cancelled: bool,
}

#[cfg(test)]
mod tests {
    use super::PickerMode;

    #[test]
    fn parses_picker_modes() {
        assert_eq!(PickerMode::parse("open"), Some(PickerMode::OpenFile));
        assert_eq!(PickerMode::parse("save"), Some(PickerMode::SaveFile));
        assert_eq!(PickerMode::parse("dir"), Some(PickerMode::SelectDirectory));
        assert!(PickerMode::OpenFile.is_picker());
        assert!(!PickerMode::Explorer.is_picker());
    }
}
