//! Package manifest — the dhpack equivalent of a Homebrew formula or Scoop manifest.
//!
//! Manifests are TOML files stored in *bucket* repositories (Git repos or OCI
//! artifacts).  A bucket is the dhpack equivalent of a Homebrew tap or a Scoop
//! bucket.
//!
//! # Format overview
//!
//! ```toml
//! name        = "ripgrep"
//! version     = "14.1.1"
//! description = "A line-oriented search tool that recursively searches the current directory for a regex pattern."
//! homepage    = "https://github.com/BurntSushi/ripgrep"
//! license     = "MIT OR Unlicense"
//!
//! [source]
//! registry = "docker.io"
//! image    = "dhpack/ripgrep"
//! # tag defaults to version; digest pins to an exact immutable content address
//! # digest = "sha256:abc..."
//!
//! [arch.x86_64-linux]
//! bins = ["rg"]
//!
//! [arch.aarch64-linux]
//! bins = ["rg"]
//!
//! [arch.x86_64-macos]
//! bins = ["rg"]
//!
//! [arch.aarch64-macos]
//! bins = ["rg"]
//!
//! [arch.x86_64-windows]
//! bins = ["rg.exe"]
//!
//! [arch.aarch64-windows]
//! bins = ["rg.exe"]
//! ```

use std::collections::HashMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// A fully-parsed package manifest.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// Package name (lower-kebab-case).
    pub name: String,

    /// Package version string.  Interpreted as SemVer where possible but any
    /// opaque string is accepted (matching Scoop's approach).
    pub version: String,

    /// Short human-readable description.
    pub description: String,

    /// Upstream project homepage URL.
    pub homepage: String,

    /// SPDX license expression.
    pub license: String,

    /// Where to pull the package artifact from.
    pub source: Source,

    /// Explicit runtime dependencies.  Each entry is `[bucket/]name[@version]`.
    #[serde(default)]
    pub depends: Vec<String>,

    /// Optional suggestions shown after install.
    #[serde(default)]
    pub suggests: Vec<String>,

    /// Per-architecture overrides.  Keys are `<arch>-<os>` target triples
    /// (e.g. `x86_64-linux`, `aarch64-windows`).
    #[serde(default)]
    pub arch: HashMap<String, ArchOverride>,

    /// Top-level (arch-independent) activation spec.  Used when arch-specific
    /// overrides are not provided.
    #[serde(default, flatten)]
    pub activation: ActivationSpec,

    /// Script lines executed (via sh on Unix, pwsh on Windows) before
    /// activation.
    #[serde(default)]
    pub pre_install: Vec<String>,

    /// Script lines executed after activation.
    #[serde(default)]
    pub post_install: Vec<String>,

    /// Script lines executed before uninstallation.
    #[serde(default)]
    pub pre_uninstall: Vec<String>,

    /// Script lines executed after uninstallation.
    #[serde(default)]
    pub post_uninstall: Vec<String>,

    /// Files / directories to persist across upgrades.
    #[serde(default)]
    pub persist: Vec<String>,

    /// `checkver` strategy used by automated version-bump tooling.
    #[serde(default)]
    pub checkver: Option<CheckVer>,

    /// Inline comments (ignored by the package manager).
    #[serde(rename = "##", default)]
    pub comments: Vec<String>,
}

/// Where to pull the package content from.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    /// OCI registry hostname.  Defaults to `"docker.io"`.
    #[serde(default = "default_registry")]
    pub registry: String,

    /// Repository path within the registry (e.g. `"dhpack/ripgrep"`).
    pub image: String,

    /// Tag to pull.  Defaults to the manifest `version` field.
    #[serde(default)]
    pub tag: Option<String>,

    /// Exact content digest.  When set, takes precedence over `tag` and pins
    /// the package to an immutable content address.
    #[serde(default)]
    pub digest: Option<String>,

    /// Fallback direct-download URLs indexed by `<arch>-<os>` triple.  Used
    /// when the OCI image does not contain a platform-specific layer and a
    /// pre-built binary can be fetched from a CDN instead.
    #[serde(default)]
    pub url: HashMap<String, UrlSource>,
}

fn default_registry() -> String {
    "docker.io".to_owned()
}

/// A direct (non-OCI) download source for a specific platform.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UrlSource {
    /// Download URL.  May contain `{version}` placeholder.
    pub url: String,

    /// Expected SHA-256 hex digest of the downloaded file.
    pub sha256: Option<String>,

    /// Sub-path inside the archive to extract.
    pub extract_dir: Option<String>,
}

/// Per-architecture activation overrides that are merged on top of the
/// top-level `ActivationSpec`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArchOverride {
    #[serde(flatten)]
    pub activation: ActivationSpec,

    /// Direct-download source for this architecture (overrides `source.url`).
    pub url: Option<UrlSource>,
}

/// How an installed package is "activated" — i.e. how it becomes usable.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ActivationSpec {
    /// Relative paths inside the package tree to expose as shims / symlinks.
    /// On Windows these become `.cmd` / `.ps1` wrappers; on Unix they are
    /// symlinks in `~/.dhpack/bin/`.
    #[serde(default)]
    pub bins: Vec<BinEntry>,

    /// Relative sub-directories to add to `PATH` (in addition to explicit
    /// `bins`).
    #[serde(default)]
    pub env_add_path: Vec<String>,

    /// Environment variables to set after install.
    #[serde(default)]
    pub env_set: HashMap<String, String>,

    /// Start-menu / applications-folder shortcuts.  Windows and macOS only.
    #[serde(default)]
    pub shortcuts: Vec<Shortcut>,
}

/// A single binary to expose.
///
/// Simple form: `bins = ["rg"]`  
/// Aliased form: `bins = [{ path = "rg", alias = "ripgrep" }]`  
/// With args:    `bins = [{ path = "rg", alias = "rg-json", args = ["--json"] }]`
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum BinEntry {
    /// Just a relative path — the shim name matches the filename stem.
    Simple(String),
    /// Full specification.
    Full(BinSpec),
}

impl BinEntry {
    pub fn path(&self) -> &str {
        match self {
            BinEntry::Simple(p) => p,
            BinEntry::Full(s) => &s.path,
        }
    }

    pub fn alias(&self) -> Option<&str> {
        match self {
            BinEntry::Simple(_) => None,
            BinEntry::Full(s) => s.alias.as_deref(),
        }
    }

    pub fn extra_args(&self) -> &[String] {
        match self {
            BinEntry::Simple(_) => &[],
            BinEntry::Full(s) => &s.args,
        }
    }

    /// The shim name: alias if set, otherwise the filename stem of path.
    pub fn shim_name(&self) -> &str {
        if let Some(a) = self.alias() {
            return a;
        }
        let p = self.path();
        Path::new(p)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(p)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BinSpec {
    pub path: String,
    pub alias: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
}

/// An application shortcut.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shortcut {
    pub target: String,
    pub name: String,
    pub args: Option<String>,
    pub icon: Option<String>,
}

/// Version-checking strategy for automated manifest updates.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum CheckVer {
    /// Simple regex applied to the homepage HTML.
    Regex(String),
    /// Structured strategy.
    Strategy(CheckVerStrategy),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CheckVerStrategy {
    pub url: Option<String>,
    pub regex: Option<String>,
    pub jsonpath: Option<String>,
    pub xpath: Option<String>,
    pub github: Option<String>,
    pub script: Option<Vec<String>>,
}

// ---------------------------------------------------------------------------
// Parsing helpers
// ---------------------------------------------------------------------------

impl Manifest {
    /// Parse a manifest from a TOML string.
    pub fn from_toml(s: &str) -> crate::Result<Self> {
        toml::from_str(s).map_err(|e| anyhow::anyhow!("failed to parse manifest TOML: {e}"))
    }

    /// Parse a manifest from a file.
    pub fn from_file(path: &Path) -> crate::Result<Self> {
        let content = std::fs::read_to_string(path)
            .map_err(|e| anyhow::anyhow!("cannot read manifest file {}: {e}", path.display()))?;
        Self::from_toml(&content)
            .map_err(|e| anyhow::anyhow!("invalid manifest at {}: {e}", path.display()))
    }

    /// Serialize to pretty TOML.
    pub fn to_toml(&self) -> crate::Result<String> {
        toml::to_string_pretty(self).map_err(|e| anyhow::anyhow!("failed to serialize manifest: {e}"))
    }

    /// Return the OCI reference this manifest resolves to, as a string.
    ///
    /// Examples:
    /// - `"docker.io/dhpack/ripgrep:14.1.1"`
    /// - `"ghcr.io/org/tool@sha256:abc..."`
    pub fn oci_ref(&self) -> String {
        let tag = self
            .source
            .tag
            .as_deref()
            .unwrap_or(&self.version);

        if let Some(digest) = &self.source.digest {
            format!("{}/{}@{}", self.source.registry, self.source.image, digest)
        } else {
            format!("{}/{}:{}", self.source.registry, self.source.image, tag)
        }
    }

    /// Return the effective `ActivationSpec` for a given platform target
    /// triple (e.g. `"x86_64-linux"`).  Falls back to the top-level spec when
    /// no arch-specific override exists.
    pub fn activation_for(&self, target: &str) -> &ActivationSpec {
        self.arch
            .get(target)
            .map(|a| &a.activation)
            .unwrap_or(&self.activation)
    }

    /// Return the direct-download `UrlSource` for a given target triple, if
    /// any.
    pub fn url_source_for(&self, target: &str) -> Option<&UrlSource> {
        // Check arch-level override first, then source.url.
        if let Some(arch_override) = self.arch.get(target) {
            if let Some(ref u) = arch_override.url {
                return Some(u);
            }
        }
        self.source.url.get(target)
    }
}

/// A resolved dependency name with optional bucket and version constraint.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DepRef {
    pub bucket: Option<String>,
    pub name: String,
    pub version_req: Option<String>,
}

impl DepRef {
    /// Parse a dependency string like `"main/curl@>=7.0"`, `"curl"`, or
    /// `"curl@7.88.1"`.
    pub fn parse(s: &str) -> crate::Result<Self> {
        let (bucket_name, ver) = match s.split_once('@') {
            Some((left, v)) => (left, Some(v.to_owned())),
            None => (s, None),
        };
        let (bucket, name) = match bucket_name.split_once('/') {
            Some((b, n)) => (Some(b.to_owned()), n.to_owned()),
            None => (None, bucket_name.to_owned()),
        };
        Ok(DepRef {
            bucket,
            name,
            version_req: ver,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_minimal() {
        let toml = r#"
name        = "test-pkg"
version     = "1.0.0"
description = "A test package"
homepage    = "https://example.com"
license     = "MIT"

[source]
image = "dhpack/test-pkg"
"#;
        let m = Manifest::from_toml(toml).unwrap();
        assert_eq!(m.name, "test-pkg");
        assert_eq!(m.source.registry, "docker.io");
        assert_eq!(m.oci_ref(), "docker.io/dhpack/test-pkg:1.0.0");
    }

    #[test]
    fn dep_ref_parse() {
        let d = DepRef::parse("main/curl@>=7.0").unwrap();
        assert_eq!(d.bucket.as_deref(), Some("main"));
        assert_eq!(d.name, "curl");
        assert_eq!(d.version_req.as_deref(), Some(">=7.0"));
    }
}
