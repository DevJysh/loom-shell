//! Schema, TOML manifest parser, and directory validator for Loom Hub extensions.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Maximum combined asset size permitted inside an individual plugin directory (`16 MiB`).
pub const MAX_PLUGIN_ASSET_BYTES: u64 = 16 * 1024 * 1024;

/// Category of package distributed through Loom Hub.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PluginKind {
    /// Custom shell layout preset.
    Layout,
    /// Bar widget component.
    BarWidget,
    /// Desktop canvas widget component.
    DesktopWidget,
    /// Lockscreen widget component.
    LockWidget,
    /// Color palette and style preset.
    Theme,
    /// External application color template.
    Template,
    /// Integrated web application entry.
    WebApp,
}

/// Explicit capability requested by a Loom Hub plugin.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "arg", rename_all = "kebab-case")]
pub enum Capability {
    /// Read-only access to Niri workspace and window state.
    NiriRead,
    /// Control MPRIS media playback.
    MediaControl,
    /// Read hardware and system telemetry snapshots.
    SysmonRead,
    /// Perform outbound network requests.
    Network,
    /// Execute a specific allowlisted command binary.
    Exec(String),
}

/// Metadata describing a Loom Hub package and its runtime boundaries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginManifest {
    /// Globally unique identifier in `<author>/<name>` form.
    pub id: String,
    /// Semantic version string.
    pub version: String,
    /// Package category.
    pub kind: PluginKind,
    /// Entrypoint script or palette filename relative to the plugin directory.
    #[serde(default = "default_entry")]
    pub entry: String,
    /// Short human-readable summary.
    #[serde(default)]
    pub description: String,
    /// Plugin author handle.
    #[serde(default)]
    pub author: String,
    /// Optional lowercase hex SHA-256 checksum for published bundles.
    #[serde(default)]
    pub sha256: Option<String>,
    /// Capabilities required at runtime.
    #[serde(default)]
    pub capabilities: Vec<Capability>,
}

fn default_entry() -> String {
    "main.luau".to_owned()
}

/// Validation failure returned by [`PluginManifest::validate`] or [`validate_plugin_dir`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ValidationError {
    /// Package identifier is missing the `<author>/<name>` delimiter or has empty segments.
    #[error("invalid plugin id: expected `<author>/<name>`")]
    InvalidId,
    /// Version string is empty.
    #[error("plugin version must not be empty")]
    EmptyVersion,
    /// Entry file path escapes directory or is empty.
    #[error("invalid plugin entry path")]
    InvalidEntry,
    /// SHA-256 digest is present but is not a 64-character hexadecimal string.
    #[error("invalid sha256 digest: expected 64 hex characters")]
    InvalidSha256,
    /// Manifest file `plugin.toml` missing or unreadable.
    #[error("failed to read plugin manifest: {0}")]
    Io(String),
    /// Manifest TOML failed to parse.
    #[error("invalid plugin.toml syntax: {0}")]
    Toml(String),
    /// Declared entrypoint script/asset does not exist inside plugin directory.
    #[error("plugin entrypoint `{0}` missing")]
    MissingEntry(String),
    /// Plugin directory exceeds the `16 MiB` asset budget.
    #[error("plugin directory exceeds maximum size ({0} bytes)")]
    Oversized(u64),
    /// `Exec` capability contains an empty or unsafe command string.
    #[error("invalid exec capability command")]
    InvalidCapability,
}

impl PluginManifest {
    /// Parses a plugin manifest from a TOML string and checks structural invariants.
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError`] if TOML parsing fails or required fields are malformed.
    pub fn from_toml_str(raw: &str) -> Result<Self, ValidationError> {
        let parsed: Self =
            toml::from_str(raw).map_err(|err| ValidationError::Toml(err.to_string()))?;
        parsed.validate()?;
        Ok(parsed)
    }

    /// Validates structural manifest invariants before installation or execution.
    ///
    /// # Errors
    ///
    /// Returns a [`ValidationError`] if the package identifier, version, entry path, capabilities,
    /// or optional SHA-256 digest is malformed.
    pub fn validate(&self) -> Result<(), ValidationError> {
        let mut parts = self.id.split('/');
        let valid_id = match (parts.next(), parts.next(), parts.next()) {
            (Some(author), Some(name), None) => {
                !author.is_empty()
                    && !name.is_empty()
                    && author
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                    && name
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            }
            _ => false,
        };
        if !valid_id {
            return Err(ValidationError::InvalidId);
        }

        if self.version.trim().is_empty() {
            return Err(ValidationError::EmptyVersion);
        }

        if self.entry.trim().is_empty()
            || self.entry.contains("..")
            || Path::new(&self.entry).is_absolute()
        {
            return Err(ValidationError::InvalidEntry);
        }

        if let Some(ref digest) = self.sha256 {
            let valid_sha = digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit());
            if !valid_sha {
                return Err(ValidationError::InvalidSha256);
            }
        }

        for cap in &self.capabilities {
            if let Capability::Exec(cmd) = cap {
                if cmd.trim().is_empty() || cmd.contains('\0') {
                    return Err(ValidationError::InvalidCapability);
                }
            }
        }

        Ok(())
    }
}

/// Validates a plugin directory containing `plugin.toml`, its declared entrypoint, and asset size.
///
/// # Errors
///
/// Returns [`ValidationError`] on missing files, invalid manifest syntax, missing entrypoint, or
/// directory size exceeding [`MAX_PLUGIN_ASSET_BYTES`].
pub fn validate_plugin_dir(dir: &Path) -> Result<PluginManifest, ValidationError> {
    let manifest_path = dir.join("plugin.toml");
    let raw = fs::read_to_string(&manifest_path).map_err(|e| ValidationError::Io(e.to_string()))?;
    let manifest = PluginManifest::from_toml_str(&raw)?;

    let entry_path = dir.join(&manifest.entry);
    if !entry_path.is_file() {
        return Err(ValidationError::MissingEntry(manifest.entry));
    }

    let total_bytes = dir_byte_size(dir).map_err(|e| ValidationError::Io(e.to_string()))?;
    if total_bytes > MAX_PLUGIN_ASSET_BYTES {
        return Err(ValidationError::Oversized(total_bytes));
    }

    Ok(manifest)
}

fn dir_byte_size(path: &Path) -> std::io::Result<u64> {
    let mut total = 0_u64;
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let meta = entry.metadata()?;
        if meta.is_dir() {
            total = total.saturating_add(dir_byte_size(&entry.path())?);
        } else {
            total = total.saturating_add(meta.len());
        }
    }
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::{validate_plugin_dir, Capability, PluginKind, PluginManifest, ValidationError};

    #[test]
    fn parses_and_validates_toml_manifest() {
        let toml = r#"
id = "loom/chronicle-clock"
version = "0.1.0"
kind = "desktop-widget"
entry = "clock.luau"
author = "DevJysh"
description = "Graphic-novel masthead clock"

[[capabilities]]
kind = "niri-read"
"#;
        let manifest = PluginManifest::from_toml_str(toml).expect("valid plugin toml");
        assert_eq!(manifest.kind, PluginKind::DesktopWidget);
        assert_eq!(manifest.capabilities, vec![Capability::NiriRead]);
    }

    #[test]
    fn rejects_invalid_sha256_and_parent_escape_entry() {
        let manifest = PluginManifest {
            id: "loom/chronicle-clock".to_owned(),
            version: "0.1.0".to_owned(),
            kind: PluginKind::DesktopWidget,
            entry: "main.luau".to_owned(),
            description: String::new(),
            author: String::new(),
            sha256: Some("not-a-digest".to_owned()),
            capabilities: Vec::new(),
        };
        assert_eq!(manifest.validate(), Err(ValidationError::InvalidSha256));

        let escaped = PluginManifest {
            entry: "../secret.luau".to_owned(),
            sha256: None,
            ..manifest
        };
        assert_eq!(escaped.validate(), Err(ValidationError::InvalidEntry));
    }

    #[test]
    fn validates_plugin_directory_structure() {
        let dir = std::env::temp_dir().join(format!("loom-hub-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");
        std::fs::write(
            dir.join("plugin.toml"),
            "id = \"dev/sample\"\nversion = \"0.1.0\"\nkind = \"bar-widget\"\n",
        )
        .expect("write toml");
        std::fs::write(dir.join("main.luau"), "return {}").expect("write entry");

        let parsed = validate_plugin_dir(&dir).expect("directory should pass");
        assert_eq!(parsed.id, "dev/sample");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
