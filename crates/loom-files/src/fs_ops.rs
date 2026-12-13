//! Non-blocking filesystem listing, search, archive inspection/extraction, trash, and undo/redo.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use flate2::read::GzDecoder;
use loom_core::fuzzy::fuzzy_match;
use loom_qs::arena::VectorIcon;

/// Semantic category assigned from file extension or metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EntryKind {
    /// Directory / folder.
    Directory,
    /// Raster or vector image.
    Image,
    /// Plain text, markdown, config, or source code.
    Text,
    /// `.zip`, `.tar`, `.tar.gz`, `.tgz` archive.
    Archive,
    /// Audio file.
    Audio,
    /// Video file.
    Video,
    /// Other regular file.
    File,
}

impl EntryKind {
    /// Returns the matching comic vector icon for this entry kind.
    #[must_use]
    pub const fn icon(self) -> VectorIcon {
        match self {
            Self::Directory => VectorIcon::Folder,
            Self::Image => VectorIcon::Image,
            Self::Archive => VectorIcon::Archive,
            Self::Audio => VectorIcon::Music,
            Self::Text | Self::Video | Self::File => VectorIcon::File,
        }
    }
}

/// Column sort field for directory views.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SortKey {
    /// Alphabetical name (directories first).
    #[default]
    Name,
    /// Byte size.
    Size,
    /// Modification timestamp.
    Modified,
    /// File kind / extension.
    Kind,
}

/// Metadata for a single filesystem entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEntry {
    /// Filename only.
    pub name: String,
    /// Full path on disk.
    pub path: PathBuf,
    /// True if directory (or symlink to directory).
    pub is_dir: bool,
    /// True if dotfile.
    pub is_hidden: bool,
    /// File size in bytes.
    pub size_bytes: u64,
    /// Modification timestamp in Unix seconds.
    pub modified_secs: u64,
    /// Classified entry category.
    pub kind: EntryKind,
}

/// Sidebar location or mounted drive entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceItem {
    /// Display title in the sidebar.
    pub label: String,
    /// Target filesystem directory.
    pub path: PathBuf,
    /// Sidebar icon.
    pub icon: VectorIcon,
}

/// Single entry inside a `.zip`, `.tar`, or `.tar.gz` archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveEntry {
    /// Relative path inside archive.
    pub name: String,
    /// Uncompressed size in bytes.
    pub size_bytes: u64,
    /// True if directory entry.
    pub is_dir: bool,
}

/// Reversible file operation stored in [`UndoStack`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UndoAction {
    /// File or folder renamed/moved between `from` and `to`.
    RenameOrMove {
        /// Source path before action.
        from: PathBuf,
        /// Destination path after action.
        to: PathBuf,
    },
    /// Directory created at `path`.
    CreateDir {
        /// Created directory path.
        path: PathBuf,
    },
}

/// Undo/Redo history stack for filesystem actions.
#[derive(Debug, Default, Clone)]
pub struct UndoStack {
    undo_log: Vec<UndoAction>,
    redo_log: Vec<UndoAction>,
}

impl UndoStack {
    /// Creates an empty undo/redo stack.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Renames or moves `from` -> `to` and records the action for undo.
    ///
    /// # Errors
    ///
    /// Returns an `io::Error` if the filesystem rename/move fails.
    pub fn rename_or_move(&mut self, from: &Path, to: &Path) -> io::Result<()> {
        fs::rename(from, to)?;
        self.undo_log.push(UndoAction::RenameOrMove {
            from: from.to_path_buf(),
            to: to.to_path_buf(),
        });
        self.redo_log.clear();
        Ok(())
    }

    /// Creates directory `path` and records it for undo.
    ///
    /// # Errors
    ///
    /// Returns an `io::Error` if directory creation fails.
    pub fn create_dir(&mut self, path: &Path) -> io::Result<()> {
        fs::create_dir(path)?;
        self.undo_log.push(UndoAction::CreateDir {
            path: path.to_path_buf(),
        });
        self.redo_log.clear();
        Ok(())
    }

    /// Reverts the most recent recorded operation.
    ///
    /// # Errors
    ///
    /// Returns an `io::Error` if reverting the operation on disk fails.
    pub fn undo(&mut self) -> io::Result<Option<String>> {
        let Some(action) = self.undo_log.pop() else {
            return Ok(None);
        };
        let label = match &action {
            UndoAction::RenameOrMove { from, to } => {
                fs::rename(to, from)?;
                format!("Restored {}", from.display())
            }
            UndoAction::CreateDir { path } => {
                fs::remove_dir(path)?;
                format!("Removed {}", path.display())
            }
        };
        self.redo_log.push(action);
        Ok(Some(label))
    }

    /// Re-applies the most recently undone operation.
    ///
    /// # Errors
    ///
    /// Returns an `io::Error` if re-applying the operation fails.
    pub fn redo(&mut self) -> io::Result<Option<String>> {
        let Some(action) = self.redo_log.pop() else {
            return Ok(None);
        };
        let label = match &action {
            UndoAction::RenameOrMove { from, to } => {
                fs::rename(from, to)?;
                format!("Moved to {}", to.display())
            }
            UndoAction::CreateDir { path } => {
                fs::create_dir(path)?;
                format!("Recreated {}", path.display())
            }
        };
        self.undo_log.push(action);
        Ok(Some(label))
    }

    /// Returns `(undo_count, redo_count)`.
    #[must_use]
    pub fn counts(&self) -> (usize, usize) {
        (self.undo_log.len(), self.redo_log.len())
    }
}

/// Lists and sorts directory entries safely.
#[must_use]
pub fn list_directory(
    dir: &Path,
    show_hidden: bool,
    sort_key: SortKey,
    ascending: bool,
    filter_query: &str,
) -> Vec<FileEntry> {
    let Ok(read_dir) = fs::read_dir(dir) else {
        return Vec::new();
    };

    let mut entries = Vec::new();
    let trimmed_filter = filter_query.trim();

    for item in read_dir.flatten() {
        let name = item.file_name().to_string_lossy().into_owned();
        let is_hidden = name.starts_with('.');
        if !show_hidden && is_hidden {
            continue;
        }
        if !trimmed_filter.is_empty() && fuzzy_match(trimmed_filter, &name).is_none() {
            continue;
        }

        let path = item.path();
        let meta = fs::metadata(&path).ok();
        let is_dir = meta.as_ref().is_some_and(fs::Metadata::is_dir);
        let size_bytes = if is_dir {
            0
        } else {
            meta.as_ref().map_or(0, fs::Metadata::len)
        };
        let modified_secs = meta
            .as_ref()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs());
        let kind = classify_entry(&path, is_dir);

        entries.push(FileEntry {
            name,
            path,
            is_dir,
            is_hidden,
            size_bytes,
            modified_secs,
            kind,
        });
    }

    entries.sort_by(|a, b| {
        // Always keep folders grouped before regular files.
        let dir_ord = b.is_dir.cmp(&a.is_dir);
        if dir_ord != std::cmp::Ordering::Equal {
            return dir_ord;
        }
        let field_ord = match sort_key {
            SortKey::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            SortKey::Size => a.size_bytes.cmp(&b.size_bytes),
            SortKey::Modified => a.modified_secs.cmp(&b.modified_secs),
            SortKey::Kind => a.kind.cmp(&b.kind),
        };
        let ord = if ascending {
            field_ord
        } else {
            field_ord.reverse()
        };
        ord.then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    entries
}

/// Recursively searches inside `root` up to `max_results` matching entries.
#[must_use]
pub fn recursive_search(
    root: &Path,
    query: &str,
    show_hidden: bool,
    max_results: usize,
) -> Vec<FileEntry> {
    let mut results = Vec::new();
    let mut stack = vec![root.to_path_buf()];

    while let Some(dir) = stack.pop() {
        if results.len() >= max_results {
            break;
        }
        let Ok(iter) = fs::read_dir(&dir) else {
            continue;
        };
        for item in iter.flatten() {
            let name = item.file_name().to_string_lossy().into_owned();
            let is_hidden = name.starts_with('.');
            if !show_hidden && is_hidden {
                continue;
            }
            let path = item.path();
            let is_dir = path.is_dir();
            if is_dir {
                stack.push(path.clone());
            }
            if query.trim().is_empty() || fuzzy_match(query, &name).is_some() {
                let meta = fs::metadata(&path).ok();
                results.push(FileEntry {
                    name,
                    path,
                    is_dir,
                    is_hidden,
                    size_bytes: meta.as_ref().map_or(0, fs::Metadata::len),
                    modified_secs: 0,
                    kind: classify_entry(&item.path(), is_dir),
                });
                if results.len() >= max_results {
                    break;
                }
            }
        }
    }

    results
}

/// Inspects entries inside a `.zip`, `.tar`, `.tar.gz`, or `.tgz` archive without extracting.
#[must_use]
fn has_ext(path: &Path, expected: &str) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case(expected))
}

fn is_tar_gz(path: &Path) -> bool {
    path.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
        let lower = n.to_ascii_lowercase();
        lower.strip_suffix(".tar.gz").is_some()
    }) || has_ext(path, "tgz")
}

/// Lists entries inside `.zip`, `.tar`, or `.tar.gz`/`.tgz` archives.
#[must_use]
pub fn inspect_archive(path: &Path) -> Vec<ArchiveEntry> {
    if has_ext(path, "zip") {
        let Ok(file) = File::open(path) else {
            return Vec::new();
        };
        let Ok(mut zip) = zip::ZipArchive::new(file) else {
            return Vec::new();
        };
        let mut list = Vec::new();
        for idx in 0..zip.len().min(64) {
            if let Ok(entry) = zip.by_index(idx) {
                list.push(ArchiveEntry {
                    name: entry.name().to_owned(),
                    size_bytes: entry.size(),
                    is_dir: entry.is_dir(),
                });
            }
        }
        return list;
    }

    if is_tar_gz(path) {
        let Ok(file) = File::open(path) else {
            return Vec::new();
        };
        let dec = GzDecoder::new(file);
        let mut archive = tar::Archive::new(dec);
        return collect_tar_entries(&mut archive);
    }

    if has_ext(path, "tar") {
        let Ok(file) = File::open(path) else {
            return Vec::new();
        };
        let mut archive = tar::Archive::new(file);
        return collect_tar_entries(&mut archive);
    }

    Vec::new()
}

fn collect_tar_entries<R: io::Read>(archive: &mut tar::Archive<R>) -> Vec<ArchiveEntry> {
    let Ok(entries) = archive.entries() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten().take(64) {
        let name = entry
            .path()
            .map_or_else(|_| String::new(), |p| p.display().to_string());
        let is_dir = entry.header().entry_type().is_dir();
        let size_bytes = entry.size();
        out.push(ArchiveEntry {
            name,
            size_bytes,
            is_dir,
        });
    }
    out
}

/// Extracts a `.zip`, `.tar`, or `.tar.gz` archive safely into `dest_dir`.
///
/// # Errors
///
/// Returns an `io::Error` if the archive format is unsupported, unreadable, or extraction fails.
pub fn extract_archive(archive_path: &Path, dest_dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dest_dir)?;

    if has_ext(archive_path, "zip") {
        let file = File::open(archive_path)?;
        let mut zip = zip::ZipArchive::new(file).map_err(io::Error::other)?;
        zip.extract(dest_dir).map_err(io::Error::other)?;
        return Ok(());
    }

    if is_tar_gz(archive_path) {
        let file = File::open(archive_path)?;
        let mut archive = tar::Archive::new(GzDecoder::new(file));
        archive.unpack(dest_dir)?;
        return Ok(());
    }

    if has_ext(archive_path, "tar") {
        let file = File::open(archive_path)?;
        let mut archive = tar::Archive::new(file);
        archive.unpack(dest_dir)?;
        return Ok(());
    }

    Err(io::Error::new(
        io::ErrorKind::InvalidInput,
        "unsupported archive format",
    ))
}

/// Moves selected paths into the desktop Trash using XDG trash rules.
///
/// # Errors
///
/// Returns an `io::Error` if trashing fails.
pub fn move_to_trash(paths: &[PathBuf]) -> io::Result<()> {
    trash::delete_all(paths).map_err(io::Error::other)
}

/// Discovers standard XDG user places alongside mounted external/network filesystems.
#[must_use]
pub fn discover_places() -> Vec<PlaceItem> {
    let mut places = Vec::new();
    if let Some(home) = dirs::home_dir() {
        places.push(PlaceItem {
            label: "Home".to_owned(),
            path: home,
            icon: VectorIcon::Folder,
        });
    }
    for (label, dir_opt, icon) in [
        ("Desktop", dirs::desktop_dir(), VectorIcon::Window),
        ("Documents", dirs::document_dir(), VectorIcon::File),
        ("Downloads", dirs::download_dir(), VectorIcon::Updates),
        ("Pictures", dirs::picture_dir(), VectorIcon::Image),
        ("Music", dirs::audio_dir(), VectorIcon::Music),
    ] {
        if let Some(dir) = dir_opt {
            if dir.exists() {
                places.push(PlaceItem {
                    label: label.to_owned(),
                    path: dir,
                    icon,
                });
            }
        }
    }

    // Parse mounted removable / media drives from /proc/mounts.
    if let Ok(mounts) = fs::read_to_string("/proc/mounts") {
        for line in mounts.lines() {
            let mut cols = line.split_whitespace();
            let Some(_dev) = cols.next() else { continue };
            let Some(mount_point) = cols.next() else {
                continue;
            };
            if mount_point.starts_with("/run/media/") || mount_point.starts_with("/mnt/") {
                let p = PathBuf::from(mount_point);
                let label = p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("Drive")
                    .to_owned();
                places.push(PlaceItem {
                    label,
                    path: p,
                    icon: VectorIcon::Archive,
                });
            }
        }
    }

    places
}

/// Formats a byte count into human-readable units (`412 B`, `12.4 KiB`, `3.1 MiB`, etc.).
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn format_bytes(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = KIB * 1024.0;
    const GIB: f64 = MIB * 1024.0;
    let b = bytes as f64;
    if b >= GIB {
        format!("{:.1} GiB", b / GIB)
    } else if b >= MIB {
        format!("{:.1} MiB", b / MIB)
    } else if b >= KIB {
        format!("{:.1} KiB", b / KIB)
    } else {
        format!("{bytes} B")
    }
}

/// Classifies an entry path into an [`EntryKind`] for icons and preview handling.
#[must_use]
pub fn classify_entry(path: &Path, is_dir: bool) -> EntryKind {
    if is_dir {
        return EntryKind::Directory;
    }
    if is_tar_gz(path)
        || has_ext(path, "zip")
        || has_ext(path, "tar")
        || has_ext(path, "7z")
        || has_ext(path, "xz")
    {
        return EntryKind::Archive;
    }

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "svg" | "gif" => EntryKind::Image,
        "txt" | "md" | "rs" | "toml" | "json" | "kdl" | "luau" | "lua" | "py" | "ts" | "js"
        | "yaml" | "yml" | "css" | "html" | "sh" | "conf" | "log" => EntryKind::Text,
        "mp3" | "flac" | "ogg" | "opus" | "wav" | "m4a" => EntryKind::Audio,
        "mp4" | "mkv" | "webm" | "mov" => EntryKind::Video,
        _ => EntryKind::File,
    }
}

#[cfg(test)]
mod tests {
    use super::{extract_archive, inspect_archive, list_directory, SortKey, UndoStack};
    use std::fs::{self, File};
    use std::io::Write;

    #[test]
    fn lists_directories_and_supports_undo_redo() {
        let base = std::env::temp_dir().join(format!("loom-files-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).expect("mkdir");
        fs::write(base.join("alpha.txt"), "hello world").expect("write");
        fs::write(base.join(".hidden"), "secret").expect("write hidden");
        fs::create_dir_all(base.join("sub")).expect("mkdir sub");

        let visible = list_directory(&base, false, SortKey::Name, true, "");
        assert_eq!(visible.len(), 2);
        assert!(visible[0].is_dir);
        assert_eq!(visible[1].name, "alpha.txt");

        let with_hidden = list_directory(&base, true, SortKey::Name, true, "");
        assert_eq!(with_hidden.len(), 3);

        let mut stack = UndoStack::new();
        let src = base.join("alpha.txt");
        let dst = base.join("beta.txt");
        stack.rename_or_move(&src, &dst).expect("rename");
        assert!(dst.exists() && !src.exists());
        stack.undo().expect("undo");
        assert!(src.exists() && !dst.exists());
        stack.redo().expect("redo");
        assert!(dst.exists());

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn inspects_and_extracts_zip_archive() {
        let base = std::env::temp_dir().join(format!("loom-files-zip-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).expect("mkdir");

        let zip_path = base.join("sample.zip");
        {
            let f = File::create(&zip_path).expect("zip create");
            let mut zw = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("notes.txt", opts).expect("start_file");
            zw.write_all(b"loom files test").expect("write");
            zw.finish().expect("finish");
        }

        let entries = inspect_archive(&zip_path);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "notes.txt");

        let out_dir = base.join("out");
        extract_archive(&zip_path, &out_dir).expect("extract");
        assert_eq!(
            fs::read_to_string(out_dir.join("notes.txt")).expect("read"),
            "loom files test"
        );
        let _ = fs::remove_dir_all(&base);
    }
}
