//! Application discovery (`.desktop`, `$PATH`, SSH hosts, emoji catalog) and frecency store.

use std::collections::{BTreeSet, HashMap};
use std::env;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

/// Parsed XDG desktop application entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesktopEntry {
    /// Desktop file identifier (e.g. `com.mitchellh.ghostty`).
    pub id: String,
    /// Human-readable display name.
    pub name: String,
    /// Generic description or subtitle.
    pub generic_name: String,
    /// Executable command line with desktop field codes stripped.
    pub exec: String,
    /// Icon theme identifier or absolute icon path.
    pub icon: String,
    /// Desktop categories.
    pub categories: Vec<String>,
    /// Extra search keywords.
    pub keywords: Vec<String>,
    /// True if application runs inside a terminal emulator.
    pub terminal: bool,
}

impl DesktopEntry {
    /// Parses a `.desktop` file string from `[Desktop Entry]`.
    #[must_use]
    pub fn parse_str(id: String, raw: &str) -> Option<Self> {
        let mut in_main_section = false;
        let mut entry_type = String::new();
        let mut name = String::new();
        let mut generic_name = String::new();
        let mut exec = String::new();
        let mut icon = String::new();
        let mut categories = Vec::new();
        let mut keywords = Vec::new();
        let mut terminal = false;
        let mut no_display = false;
        let mut hidden = false;

        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if trimmed.starts_with('[') {
                in_main_section = trimmed == "[Desktop Entry]";
                continue;
            }
            if !in_main_section {
                continue;
            }
            let Some((key, val)) = trimmed.split_once('=') else {
                continue;
            };
            let key = key.trim();
            let val = val.trim();
            match key {
                "Type" => val.clone_into(&mut entry_type),
                "Name" => val.clone_into(&mut name),
                "GenericName" | "Comment" if generic_name.is_empty() => {
                    val.clone_into(&mut generic_name);
                }
                "Exec" => exec = clean_exec_field_codes(val),
                "Icon" => val.clone_into(&mut icon),
                "Categories" => {
                    categories = val
                        .split(';')
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                        .collect();
                }
                "Keywords" => {
                    keywords = val
                        .split(';')
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                        .collect();
                }
                "Terminal" => terminal = val.eq_ignore_ascii_case("true"),
                "NoDisplay" => no_display = val.eq_ignore_ascii_case("true"),
                "Hidden" => hidden = val.eq_ignore_ascii_case("true"),
                _ => {}
            }
        }

        if entry_type != "Application" || no_display || hidden || name.is_empty() || exec.is_empty()
        {
            return None;
        }

        Some(Self {
            id,
            name,
            generic_name,
            exec,
            icon,
            categories,
            keywords,
            terminal,
        })
    }

    /// Spawns this application detached via `sh -c`.
    pub fn launch(&self) {
        let cmd_str = if self.terminal {
            format!("ghostty -e {}", self.exec)
        } else {
            self.exec.clone()
        };
        let _ = Command::new("sh").arg("-c").arg(cmd_str).spawn();
    }
}

/// Strips `%f`, `%F`, `%u`, `%U`, `%i`, `%c`, `%k` placeholders from desktop `Exec` lines.
#[must_use]
pub fn clean_exec_field_codes(exec: &str) -> String {
    let parts: Vec<&str> = exec
        .split_whitespace()
        .filter(|tok| {
            !matches!(
                *tok,
                "%f" | "%F"
                    | "%u"
                    | "%U"
                    | "%i"
                    | "%c"
                    | "%k"
                    | "%d"
                    | "%D"
                    | "%n"
                    | "%N"
                    | "%v"
                    | "%m"
            )
        })
        .collect();
    parts.join(" ")
}

/// Scans standard XDG desktop application directories and returns sorted, deduplicated entries.
#[must_use]
pub fn discover_desktop_entries() -> Vec<DesktopEntry> {
    let mut dirs_to_scan: Vec<PathBuf> = Vec::new();
    if let Some(data_local) = dirs::data_local_dir() {
        dirs_to_scan.push(data_local.join("applications"));
    }
    if let Some(xdg_dirs) = env::var_os("XDG_DATA_DIRS") {
        for base in env::split_paths(&xdg_dirs) {
            dirs_to_scan.push(base.join("applications"));
        }
    } else {
        dirs_to_scan.push(PathBuf::from("/usr/local/share/applications"));
        dirs_to_scan.push(PathBuf::from("/usr/share/applications"));
    }

    let mut by_id: HashMap<String, DesktopEntry> = HashMap::new();
    // Iterate reverse so user-local directories override system-wide desktop files.
    for dir in dirs_to_scan.into_iter().rev() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if let Ok(raw) = fs::read_to_string(&path) {
                if let Some(parsed) = DesktopEntry::parse_str(stem.to_owned(), &raw) {
                    by_id.insert(stem.to_owned(), parsed);
                }
            }
        }
    }

    let mut list: Vec<DesktopEntry> = by_id.into_values().collect();
    list.sort_by_key(|a| a.name.to_lowercase());
    list
}

/// Discovers executable binary names across `$PATH`.
#[must_use]
pub fn discover_path_executables() -> Vec<String> {
    let mut set = BTreeSet::new();
    let Some(path_env) = env::var_os("PATH") else {
        return Vec::new();
    };
    for dir in env::split_paths(&path_env) {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if let Ok(meta) = path.metadata() {
                if meta.is_file() && (meta.permissions().mode() & 0o111 != 0) {
                    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                        set.insert(name.to_owned());
                    }
                }
            }
        }
    }
    set.into_iter().collect()
}

/// Parses configured host aliases from `~/.ssh/config`.
#[must_use]
pub fn discover_ssh_hosts() -> Vec<String> {
    let Some(home) = dirs::home_dir() else {
        return Vec::new();
    };
    let path = home.join(".ssh/config");
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    parse_ssh_hosts_str(&raw)
}

/// Extracts non-wildcard `Host` aliases from an SSH config snippet.
#[must_use]
pub fn parse_ssh_hosts_str(raw: &str) -> Vec<String> {
    let mut hosts = BTreeSet::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        if let Some(key) = parts.next() {
            if key.eq_ignore_ascii_case("Host") {
                for alias in parts {
                    if !alias.contains('*') && !alias.contains('?') && !alias.starts_with('!') {
                        hosts.insert(alias.to_owned());
                    }
                }
            }
        }
    }
    hosts.into_iter().collect()
}

/// Persisted frecency map recording launcher launch counts per item ID.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FrecencyStore {
    /// Launch counts keyed by item ID.
    pub counts: HashMap<String, u32>,
}

impl FrecencyStore {
    /// Loads frecency counts from `~/.local/share/loom/frecency.json`.
    #[must_use]
    pub fn load() -> Self {
        let path = store_path();
        fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    /// Increments launch frequency for `id` and persists atomically.
    pub fn record(&mut self, id: &str) {
        let entry = self.counts.entry(id.to_owned()).or_insert(0);
        *entry = entry.saturating_add(1);
        let path = store_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let tmp = path.with_extension("json.tmp");
            if fs::write(&tmp, json).is_ok() {
                let _ = fs::rename(&tmp, path);
            }
        }
    }

    /// Returns bonus score proportional to recorded launches.
    #[must_use]
    pub fn bonus(&self, id: &str) -> i32 {
        let count = self.counts.get(id).copied().unwrap_or(0);
        #[allow(clippy::cast_possible_wrap)]
        let capped = count.min(40) as i32;
        capped * 4
    }
}

fn store_path() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| Path::new(".").to_path_buf())
        .join("loom/frecency.json")
}

/// Emoji entry used by `/emo` / Emoji launcher mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmojiEntry {
    /// Unicode glyph string.
    pub glyph: &'static str,
    /// Searchable description.
    pub name: &'static str,
}

/// Built-in curated emoji & symbol catalog.
#[must_use]
pub const fn emoji_catalog() -> &'static [EmojiEntry] {
    &[
        EmojiEntry {
            glyph: "❄️",
            name: "snowflake winter ice frost crystal",
        },
        EmojiEntry {
            glyph: "✨",
            name: "sparkles shine magic",
        },
        EmojiEntry {
            glyph: "🌙",
            name: "crescent moon night",
        },
        EmojiEntry {
            glyph: "🔥",
            name: "fire flame hot",
        },
        EmojiEntry {
            glyph: "🦀",
            name: "crab rust ferris",
        },
        EmojiEntry {
            glyph: "🚀",
            name: "rocket launch ship fast",
        },
        EmojiEntry {
            glyph: "✅",
            name: "check mark done ok",
        },
        EmojiEntry {
            glyph: "❌",
            name: "cross cancel error",
        },
        EmojiEntry {
            glyph: "⚠️",
            name: "warning alert caution",
        },
        EmojiEntry {
            glyph: "📁",
            name: "folder directory files",
        },
        EmojiEntry {
            glyph: "🎵",
            name: "music note audio track",
        },
        EmojiEntry {
            glyph: "🔊",
            name: "speaker volume sound",
        },
        EmojiEntry {
            glyph: "🔒",
            name: "lock security key",
        },
        EmojiEntry {
            glyph: "⚡",
            name: "lightning bolt fast power",
        },
        EmojiEntry {
            glyph: "🎨",
            name: "art palette colors theme",
        },
        EmojiEntry {
            glyph: "📋",
            name: "clipboard copy paste",
        },
        EmojiEntry {
            glyph: "🔍",
            name: "search magnifier find",
        },
        EmojiEntry {
            glyph: "⚙️",
            name: "settings gear config",
        },
        EmojiEntry {
            glyph: "💻",
            name: "laptop computer terminal",
        },
        EmojiEntry {
            glyph: "🌐",
            name: "globe web internet network",
        },
        EmojiEntry {
            glyph: "🐧",
            name: "penguin linux",
        },
        EmojiEntry {
            glyph: "💙",
            name: "blue heart calm",
        },
        EmojiEntry {
            glyph: "💛",
            name: "gold yellow heart",
        },
        EmojiEntry {
            glyph: "⭐",
            name: "star favorite",
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::{clean_exec_field_codes, parse_ssh_hosts_str, DesktopEntry};

    #[test]
    fn parses_desktop_entry_and_strips_field_codes() {
        let raw = r"
[Desktop Entry]
Type=Application
Name=LibreWolf
Comment=Private Web Browser
Exec=/usr/bin/librewolf %u
Icon=librewolf
Categories=Network;WebBrowser;
";
        let entry = DesktopEntry::parse_str("librewolf".to_owned(), raw).expect("parse desktop");
        assert_eq!(entry.name, "LibreWolf");
        assert_eq!(entry.exec, "/usr/bin/librewolf");
        assert_eq!(
            clean_exec_field_codes("code --new-window %F"),
            "code --new-window"
        );
    }

    #[test]
    fn parses_ssh_hosts_ignoring_wildcards() {
        let raw = "Host prod-box staging\n  User deploy\nHost *\n  AddKeysToAgent yes\n";
        let hosts = parse_ssh_hosts_str(raw);
        assert_eq!(hosts, vec!["prod-box", "staging"]);
    }
}
