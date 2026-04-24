//! Dependency resolution — depth-first topological sort with cycle detection.
//!
//! Mirrors Scoop's `Get-Dependency` algorithm but operates on dhpack manifests
//! loaded from a `Registry`.

use std::collections::HashSet;

use crate::manifest::{DepRef, Manifest};
use crate::Result;

/// A trait that the resolver calls to look up a manifest by name (and
/// optional bucket / version).
pub trait ManifestSource {
    fn fetch(&self, dep: &DepRef) -> Result<Manifest>;
}

/// Resolved installation order — packages ordered so each dep comes before its
/// dependents.
#[derive(Debug, Default)]
pub struct ResolutionPlan {
    /// Packages to install in order.  Each entry is (bucket, manifest).
    pub steps: Vec<(Option<String>, Manifest)>,
}

/// Resolve the transitive dependency closure of `roots` using `source`.
///
/// Returns a `ResolutionPlan` whose `steps` are topologically sorted:
/// dependencies come before the packages that need them.
pub fn resolve<S: ManifestSource>(
    roots: &[DepRef],
    source: &S,
    already_installed: &HashSet<String>,
) -> Result<ResolutionPlan> {
    let mut resolved: Vec<(Option<String>, Manifest)> = Vec::new();
    let mut resolved_set: HashSet<String> = HashSet::new();
    let mut unresolved: HashSet<String> = HashSet::new();

    for root in roots {
        dfs(root, source, already_installed, &mut resolved, &mut resolved_set, &mut unresolved)?;
    }

    Ok(ResolutionPlan { steps: resolved })
}

fn dfs<S: ManifestSource>(
    dep: &DepRef,
    source: &S,
    already_installed: &HashSet<String>,
    resolved: &mut Vec<(Option<String>, Manifest)>,
    resolved_set: &mut HashSet<String>,
    unresolved: &mut HashSet<String>,
) -> Result<()> {
    // Already scheduled — skip.
    if resolved_set.contains(&dep.name) {
        return Ok(());
    }

    // Cycle detection.
    anyhow::ensure!(
        !unresolved.contains(&dep.name),
        "circular dependency detected: {}",
        dep.name
    );

    unresolved.insert(dep.name.clone());

    let manifest = source.fetch(dep)?;

    // Recurse into dependencies.
    for dep_str in &manifest.depends {
        let child = DepRef::parse(dep_str)?;
        if !already_installed.contains(&child.name) {
            dfs(&child, source, already_installed, resolved, resolved_set, unresolved)?;
        }
    }

    unresolved.remove(&dep.name);
    resolved_set.insert(dep.name.clone());
    resolved.push((dep.bucket.clone(), manifest));

    Ok(())
}

// ---------------------------------------------------------------------------
// Simple in-memory source for tests
// ---------------------------------------------------------------------------

#[cfg(test)]
pub struct MapSource(pub std::collections::HashMap<String, Manifest>);

#[cfg(test)]
impl ManifestSource for MapSource {
    fn fetch(&self, dep: &DepRef) -> Result<Manifest> {
        self.0
            .get(&dep.name)
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("package not found: {}", dep.name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::{ActivationSpec, Source};

    fn make_manifest(name: &str, deps: &[&str]) -> Manifest {
        Manifest {
            name: name.to_owned(),
            version: "1.0.0".to_owned(),
            description: String::new(),
            homepage: String::new(),
            license: "MIT".to_owned(),
            source: Source {
                registry: "docker.io".to_owned(),
                image: format!("dhpack/{name}"),
                tag: None,
                digest: None,
                url: Default::default(),
            },
            depends: deps.iter().map(|s| s.to_string()).collect(),
            suggests: vec![],
            arch: Default::default(),
            activation: ActivationSpec::default(),
            pre_install: vec![],
            post_install: vec![],
            pre_uninstall: vec![],
            post_uninstall: vec![],
            persist: vec![],
            checkver: None,
            comments: vec![],
        }
    }

    #[test]
    fn basic_order() {
        let source = MapSource(
            [
                ("a".to_owned(), make_manifest("a", &["b", "c"])),
                ("b".to_owned(), make_manifest("b", &["c"])),
                ("c".to_owned(), make_manifest("c", &[])),
            ]
            .into(),
        );
        let plan = resolve(
            &[DepRef::parse("a").unwrap()],
            &source,
            &HashSet::new(),
        )
        .unwrap();
        let names: Vec<_> = plan.steps.iter().map(|(_, m)| m.name.as_str()).collect();
        // c must come before b, b before a
        assert_eq!(names, vec!["c", "b", "a"]);
    }

    #[test]
    fn cycle_detected() {
        let source = MapSource(
            [
                ("a".to_owned(), make_manifest("a", &["b"])),
                ("b".to_owned(), make_manifest("b", &["a"])),
            ]
            .into(),
        );
        let result = resolve(
            &[DepRef::parse("a").unwrap()],
            &source,
            &HashSet::new(),
        );
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("circular"));
    }
}
