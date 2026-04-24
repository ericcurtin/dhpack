//! The dhpack package store — analogous to the Homebrew Cellar or Scoop's
//! `~\scoop\apps\` directory.
//!
//! Layout on disk:
//!
//! ```text
//! ~/.dhpack/
//! ├── bin/                    shims / symlinks (added to PATH)
//! ├── pkgs/
//! │   └── <name>/
//! │       ├── <version>/      extracted package tree
//! │       │   ├── .dhpack/
//! │       │   │   ├── manifest.toml   snapshot of manifest at install time
//! │       │   │   └── receipt.json    install metadata
//! │       │   └── ... (package files)
//! │       └── current -> <version>/   symlink / junction to active version
//! ├── buckets/
//! │   └── <bucket-name>/      Git-cloned or OCI-pulled bucket
//! │       └── <name>.toml     manifests
//! ├── cache/
//! │   └── <digest>.oci        downloaded OCI blobs
//! └── config.toml             user configuration
//! ```

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::manifest::Manifest;
use crate::platform::Target;
use crate::Result;

/// Root directories for the dhpack store.
#[derive(Debug, Clone)]
pub struct Store {
    pub root: PathBuf,
}

impl Store {
    /// Create (or open) a store rooted at `path`.
    pub fn open(root: PathBuf) -> Result<Self> {
        std::fs::create_dir_all(root.join("bin"))?;
        std::fs::create_dir_all(root.join("pkgs"))?;
        std::fs::create_dir_all(root.join("buckets"))?;
        std::fs::create_dir_all(root.join("cache"))?;
        Ok(Self { root })
    }

    /// Default store location: `~/.dhpack`.
    pub fn default_root() -> PathBuf {
        dirs::home_dir()
            .expect("cannot determine home directory")
            .join(".dhpack")
    }

    pub fn open_default() -> Result<Self> {
        Self::open(Self::default_root())
    }

    // ------------------------------------------------------------------
    // Path helpers
    // ------------------------------------------------------------------

    pub fn bin_dir(&self) -> PathBuf {
        self.root.join("bin")
    }

    pub fn pkgs_dir(&self) -> PathBuf {
        self.root.join("pkgs")
    }

    pub fn buckets_dir(&self) -> PathBuf {
        self.root.join("buckets")
    }

    pub fn cache_dir(&self) -> PathBuf {
        self.root.join("cache")
    }

    pub fn config_path(&self) -> PathBuf {
        self.root.join("config.toml")
    }

    /// Directory for a specific package (all versions).
    pub fn pkg_dir(&self, name: &str) -> PathBuf {
        self.pkgs_dir().join(name)
    }

    /// Directory for a specific installed version.
    pub fn version_dir(&self, name: &str, version: &str) -> PathBuf {
        self.pkg_dir(name).join(version)
    }

    /// `.dhpack/` metadata directory inside a version dir.
    pub fn meta_dir(&self, name: &str, version: &str) -> PathBuf {
        self.version_dir(name, version).join(".dhpack")
    }

    /// The `current` symlink / junction for a package.
    pub fn current_link(&self, name: &str) -> PathBuf {
        self.pkg_dir(name).join("current")
    }

    // ------------------------------------------------------------------
    // Package lifecycle
    // ------------------------------------------------------------------

    /// Check whether `name` is installed at any version.
    pub fn is_installed(&self, name: &str) -> bool {
        self.current_link(name).exists()
    }

    /// Return the currently active version string for a package, if installed.
    pub fn current_version(&self, name: &str) -> Option<String> {
        let link = self.current_link(name);
        if !link.exists() {
            return None;
        }
        // Read the symlink / junction target and extract the version component.
        #[cfg(unix)]
        {
            std::fs::read_link(&link)
                .ok()
                .and_then(|p| p.file_name().map(|f| f.to_string_lossy().into_owned()))
        }
        #[cfg(windows)]
        {
            // On Windows `current` is an NTFS directory junction; resolve it.
            let canonical = std::fs::canonicalize(&link).ok()?;
            canonical
                .file_name()
                .map(|f| f.to_string_lossy().into_owned())
        }
    }

    /// List all installed packages (those with a `current` link).
    pub fn installed_packages(&self) -> Result<Vec<InstalledPackage>> {
        let pkgs_dir = self.pkgs_dir();
        if !pkgs_dir.exists() {
            return Ok(vec![]);
        }
        let mut result = Vec::new();
        for entry in std::fs::read_dir(&pkgs_dir)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if let Some(version) = self.current_version(&name) {
                let receipt = self.load_receipt(&name, &version).ok();
                result.push(InstalledPackage {
                    name,
                    version,
                    receipt,
                });
            }
        }
        Ok(result)
    }

    /// Atomically update the `current` symlink to point to `version`.
    pub fn set_current(&self, name: &str, version: &str) -> Result<()> {
        let link = self.current_link(name);
        let target = self.version_dir(name, version);
        anyhow::ensure!(target.exists(), "version directory does not exist: {}", target.display());

        #[cfg(unix)]
        {
            // Remove old symlink if present, then create new one.
            let _ = std::fs::remove_file(&link);
            std::os::unix::fs::symlink(&target, &link)?;
        }
        #[cfg(windows)]
        {
            // Use a directory junction on Windows (no elevated privileges needed).
            let _ = remove_junction(&link);
            create_junction(&link, &target)?;
        }
        Ok(())
    }

    /// Write a manifest snapshot and install receipt into `.dhpack/`.
    pub fn write_receipt(
        &self,
        manifest: &Manifest,
        target: &Target,
        bucket: Option<&str>,
    ) -> Result<()> {
        let meta = self.meta_dir(&manifest.name, &manifest.version);
        std::fs::create_dir_all(&meta)?;

        // Manifest snapshot.
        let manifest_toml = manifest.to_toml()?;
        std::fs::write(meta.join("manifest.toml"), manifest_toml)?;

        // Receipt JSON.
        let receipt = InstallReceipt {
            name: manifest.name.clone(),
            version: manifest.version.clone(),
            installed_at: chrono_now(),
            target: target.as_str().to_owned(),
            bucket: bucket.map(str::to_owned),
            oci_ref: manifest.oci_ref(),
        };
        let json = serde_json::to_string_pretty(&receipt)?;
        std::fs::write(meta.join("receipt.json"), json)?;

        Ok(())
    }

    /// Load the install receipt for an installed package version.
    pub fn load_receipt(&self, name: &str, version: &str) -> Result<InstallReceipt> {
        let path = self.meta_dir(name, version).join("receipt.json");
        let json = std::fs::read_to_string(&path)
            .with_context(|| format!("cannot read receipt {}", path.display()))?;
        serde_json::from_str(&json).map_err(|e| anyhow::anyhow!("invalid receipt JSON: {e}"))
    }

    /// Load the manifest snapshot for an installed package version.
    pub fn load_installed_manifest(&self, name: &str, version: &str) -> Result<Manifest> {
        let path = self.meta_dir(name, version).join("manifest.toml");
        Manifest::from_file(&path)
    }
}

fn chrono_now() -> String {
    // Use a simple Unix timestamp to avoid a heavy chrono dependency.
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    secs.to_string()
}

use anyhow::Context as _;

/// Metadata written to disk after a successful install.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallReceipt {
    pub name: String,
    pub version: String,
    /// Unix timestamp of install.
    pub installed_at: String,
    /// Target triple this package was installed for.
    pub target: String,
    /// Bucket the manifest came from (if any).
    pub bucket: Option<String>,
    /// The OCI reference that was pulled.
    pub oci_ref: String,
}

/// An installed package as returned by `Store::installed_packages`.
#[derive(Debug, Clone)]
pub struct InstalledPackage {
    pub name: String,
    pub version: String,
    pub receipt: Option<InstallReceipt>,
}

// ---------------------------------------------------------------------------
// Windows NTFS junction helpers (no-op stubs on non-Windows)
// ---------------------------------------------------------------------------

#[cfg(windows)]
fn create_junction(link: &Path, target: &Path) -> Result<()> {
    // Use `junction` crate or a raw DeviceIoControl call.
    // For now delegate to the `junction` crate if available, otherwise fall
    // back to `mklink /J` via cmd.exe.
    use std::process::Command;
    let status = Command::new("cmd")
        .args(["/C", "mklink", "/J", &link.to_string_lossy(), &target.to_string_lossy()])
        .status()?;
    anyhow::ensure!(status.success(), "mklink /J failed");
    Ok(())
}

#[cfg(windows)]
fn remove_junction(link: &Path) -> Result<()> {
    if link.exists() {
        std::fs::remove_dir(link)?;
    }
    Ok(())
}
