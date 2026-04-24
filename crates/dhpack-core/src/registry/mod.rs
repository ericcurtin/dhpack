//! Bucket management — dhpack's equivalent of Homebrew taps or Scoop buckets.
//!
//! A *bucket* is a collection of package manifests stored either as:
//! 1. A Git repository (cloned into `~/.dhpack/buckets/<name>/`)
//! 2. An OCI artifact on Docker Hub (pulled on demand)
//!
//! The default bucket is `main`, backed by Docker Hub at
//! `docker.io/dhpack/bucket-main`.

use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::manifest::{DepRef, Manifest};
use crate::resolve::ManifestSource;
use crate::store::Store;
use crate::Result;

/// A named bucket of manifests.
#[derive(Debug, Clone)]
pub struct Bucket {
    pub name: String,
    pub path: PathBuf,
}

impl Bucket {
    pub fn open(name: impl Into<String>, path: PathBuf) -> Self {
        Self { name: name.into(), path }
    }

    /// Find a manifest file by package name.
    pub fn manifest_path(&self, pkg_name: &str) -> Option<PathBuf> {
        let p = self.path.join(format!("{pkg_name}.toml"));
        if p.exists() { Some(p) } else { None }
    }

    /// Load a manifest from this bucket.
    pub fn load(&self, pkg_name: &str) -> Result<Manifest> {
        let path = self.manifest_path(pkg_name)
            .ok_or_else(|| anyhow::anyhow!("package '{}' not found in bucket '{}'", pkg_name, self.name))?;
        Manifest::from_file(&path)
    }

    /// List all manifest names in this bucket.
    pub fn list(&self) -> Result<Vec<String>> {
        let mut names = Vec::new();
        if !self.path.exists() {
            return Ok(names);
        }
        for entry in std::fs::read_dir(&self.path)? {
            let entry = entry?;
            let fname = entry.file_name();
            let s = fname.to_string_lossy();
            if s.ends_with(".toml") && !s.starts_with('.') {
                names.push(s.trim_end_matches(".toml").to_owned());
            }
        }
        names.sort();
        Ok(names)
    }

    /// Search for manifests matching `query` (regex against name + description).
    pub fn search(&self, query: &regex::Regex) -> Result<Vec<Manifest>> {
        let mut results = Vec::new();
        for name in self.list()? {
            if let Ok(m) = self.load(&name) {
                if query.is_match(&m.name) || query.is_match(&m.description) {
                    results.push(m);
                }
            }
        }
        Ok(results)
    }
}

/// The complete registry of loaded buckets.
#[derive(Debug)]
pub struct Registry {
    /// Ordered list of buckets (searched left to right on lookup).
    pub buckets: Vec<Bucket>,
}

impl Registry {
    pub fn from_store(store: &Store) -> Result<Self> {
        let dir = store.buckets_dir();
        let mut buckets = Vec::new();

        if dir.exists() {
            // Read all sub-directories as buckets, sorted for determinism.
            let mut entries: Vec<_> = std::fs::read_dir(&dir)?
                .filter_map(|e| e.ok())
                .filter(|e| e.path().is_dir())
                .collect();
            entries.sort_by_key(|e| e.file_name());

            for entry in entries {
                let name = entry.file_name().to_string_lossy().into_owned();
                buckets.push(Bucket::open(name, entry.path()));
            }
        }

        Ok(Self { buckets })
    }

    /// Find a manifest by dep reference.
    ///
    /// If `dep.bucket` is set, only that bucket is searched.  Otherwise all
    /// buckets are searched in order.
    pub fn find(&self, dep: &DepRef) -> Result<(String, Manifest)> {
        let buckets: Vec<&Bucket> = if let Some(ref b) = dep.bucket {
            self.buckets.iter().filter(|bkt| &bkt.name == b).collect()
        } else {
            self.buckets.iter().collect()
        };

        for bucket in &buckets {
            if let Ok(m) = bucket.load(&dep.name) {
                return Ok((bucket.name.clone(), m));
            }
        }

        anyhow::bail!(
            "package '{}' not found in {}",
            dep.name,
            if let Some(ref b) = dep.bucket {
                format!("bucket '{b}'")
            } else {
                "any bucket".to_owned()
            }
        )
    }

    /// Search across all buckets.
    pub fn search(&self, query: &str) -> Result<Vec<(String, Manifest)>> {
        let re = regex::Regex::new(query)
            .or_else(|_| regex::Regex::new(&regex::escape(query)))
            .map_err(|e| anyhow::anyhow!("invalid search query {query:?}: {e}"))?;

        let mut results = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for bucket in &self.buckets {
            for m in bucket.search(&re)? {
                if seen.insert(m.name.clone()) {
                    results.push((bucket.name.clone(), m));
                }
            }
        }
        Ok(results)
    }

    /// List all packages across all buckets.
    pub fn list_all(&self) -> Result<Vec<(String, String)>> {
        // Returns (bucket_name, pkg_name).
        let mut result = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for bucket in &self.buckets {
            for name in bucket.list()? {
                if seen.insert(name.clone()) {
                    result.push((bucket.name.clone(), name));
                }
            }
        }
        Ok(result)
    }
}

impl ManifestSource for Registry {
    fn fetch(&self, dep: &DepRef) -> Result<Manifest> {
        let (_, manifest) = self.find(dep)?;
        Ok(manifest)
    }
}

// ---------------------------------------------------------------------------
// Bucket configuration
// ---------------------------------------------------------------------------

/// Global list of well-known buckets (analogous to Scoop's `buckets.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KnownBuckets {
    pub buckets: HashMap<String, KnownBucket>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KnownBucket {
    /// Git repository URL.
    pub git: Option<String>,
    /// OCI image reference (Docker Hub image containing the bucket).
    pub oci: Option<String>,
    pub description: String,
}

impl KnownBuckets {
    /// The built-in list (embedded at compile time from `buckets/known.toml`).
    pub fn builtin() -> Self {
        let raw = include_str!("../../buckets/known.toml");
        toml::from_str(raw).expect("built-in buckets/known.toml is invalid")
    }
}
