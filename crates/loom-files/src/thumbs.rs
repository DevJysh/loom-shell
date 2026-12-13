//! Bounded LRU thumbnail & rich file preview loader reusing `FreeDesktop` thumbnail cache.

use std::fs;
use std::path::{Path, PathBuf};

use loom_accel::wallpaper::{load_thumbnail_cached, DecodedImage};
use loom_core::cache::ByteLruCache;
use loom_core::MemoryBudget;

use crate::fs_ops::{inspect_archive, ArchiveEntry, EntryKind, FileEntry};

/// Loaded rich preview payload shown in the `loom-files` side preview panel.
#[derive(Debug, Clone)]
pub enum PreviewContent {
    /// Scaled image thumbnail ready to blit.
    Image(DecodedImage),
    /// First lines of a UTF-8 text/code file.
    Text {
        /// Preview snippet lines.
        snippet: String,
        /// Full text read for copying.
        copyable: String,
    },
    /// Archive table of contents.
    Archive(Vec<ArchiveEntry>),
    /// Summary metadata when file has no rich inline preview.
    Metadata,
}

/// Thread-safe bounded cache loading file thumbnails & previews off-blocking-path.
pub struct PreviewStore {
    cache: ByteLruCache<PathBuf, DecodedImage>,
}

impl Default for PreviewStore {
    fn default() -> Self {
        Self::new(MemoryBudget::default())
    }
}

impl PreviewStore {
    /// Creates a preview cache honoring [`MemoryBudget::texture_cache_bytes`].
    #[must_use]
    pub fn new(budget: MemoryBudget) -> Self {
        Self {
            cache: ByteLruCache::new(budget.texture_cache_bytes),
        }
    }

    /// Loads or retrieves a cached preview payload for `entry`.
    pub fn load_preview(&mut self, entry: &FileEntry) -> PreviewContent {
        match entry.kind {
            EntryKind::Image => {
                if let Some(img) = load_thumbnail_cached(&entry.path, 240, &mut self.cache) {
                    return PreviewContent::Image(img);
                }
                PreviewContent::Metadata
            }
            EntryKind::Text => {
                if let Ok(bytes) = fs::read(&entry.path) {
                    let slice = &bytes[..bytes.len().min(4096)];
                    if let Ok(text) = std::str::from_utf8(slice) {
                        let snippet: String = text.lines().take(18).collect::<Vec<_>>().join("\n");
                        return PreviewContent::Text {
                            snippet,
                            copyable: text.to_owned(),
                        };
                    }
                }
                PreviewContent::Metadata
            }
            EntryKind::Archive => PreviewContent::Archive(inspect_archive(&entry.path)),
            _ => PreviewContent::Metadata,
        }
    }

    /// Loads a small grid icon thumbnail (`96×96`) for image entries if cached/supported.
    pub fn grid_thumbnail(&mut self, path: &Path) -> Option<DecodedImage> {
        load_thumbnail_cached(path, 96, &mut self.cache)
    }

    /// Releases cached previews.
    pub fn clear(&mut self) {
        self.cache.clear();
    }
}
