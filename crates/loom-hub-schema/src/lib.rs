//! Schema and validation primitives for Loom Hub extensions.

/// Category of package distributed through Loom Hub.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PluginKind {
    /// Complete shell layout family.
    Family,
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
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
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

/// Metadata describing a Loom Hub package and its integrity digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginManifest {
    /// Globally unique identifier in `<author>/<name>` form.
    pub id: String,
    /// Semantic version string.
    pub version: String,
    /// Package category.
    pub kind: PluginKind,
    /// Lowercase hex SHA-256 checksum of the release tarball.
    pub sha256: String,
    /// Capabilities required at runtime.
    pub capabilities: Vec<Capability>,
}

/// Validation failure returned by [`PluginManifest::validate`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValidationError {
    /// Package identifier is missing the `<author>/<name>` delimiter or has empty segments.
    InvalidId,
    /// Version string is empty.
    EmptyVersion,
    /// SHA-256 digest is not a 64-character hexadecimal string.
    InvalidSha256,
}

impl PluginManifest {
    /// Validates structural manifest invariants before installation or publication.
    ///
    /// # Errors
    ///
    /// Returns a [`ValidationError`] if the package identifier, version, or SHA-256 digest is
    /// malformed.
    pub fn validate(&self) -> Result<(), ValidationError> {
        let mut parts = self.id.split('/');
        let valid_id = match (parts.next(), parts.next(), parts.next()) {
            (Some(author), Some(name), None) => !author.is_empty() && !name.is_empty(),
            _ => false,
        };
        if !valid_id {
            return Err(ValidationError::InvalidId);
        }

        if self.version.trim().is_empty() {
            return Err(ValidationError::EmptyVersion);
        }

        let valid_sha =
            self.sha256.len() == 64 && self.sha256.bytes().all(|b| b.is_ascii_hexdigit());
        if !valid_sha {
            return Err(ValidationError::InvalidSha256);
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{Capability, PluginKind, PluginManifest, ValidationError};

    #[test]
    fn validates_well_formed_manifest() {
        let manifest = PluginManifest {
            id: "loom/chronicle-clock".to_owned(),
            version: "0.1.0".to_owned(),
            kind: PluginKind::DesktopWidget,
            sha256: "a".repeat(64),
            capabilities: vec![Capability::NiriRead],
        };
        assert_eq!(manifest.validate(), Ok(()));
    }

    #[test]
    fn rejects_invalid_sha256() {
        let manifest = PluginManifest {
            id: "loom/chronicle-clock".to_owned(),
            version: "0.1.0".to_owned(),
            kind: PluginKind::DesktopWidget,
            sha256: "not-a-digest".to_owned(),
            capabilities: Vec::new(),
        };
        assert_eq!(manifest.validate(), Err(ValidationError::InvalidSha256));
    }
}
