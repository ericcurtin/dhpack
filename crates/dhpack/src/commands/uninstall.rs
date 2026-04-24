//! `dhpack uninstall` — remove installed packages.

use anyhow::Result;
use clap::Args;
use dhpack_core::store::Store;

use crate::output;

#[derive(Args)]
pub struct UninstallArgs {
    /// Package(s) to remove.
    #[arg(required = true)]
    packages: Vec<String>,

    /// Also remove persisted data.
    #[arg(short, long)]
    purge: bool,
}

pub async fn run(args: UninstallArgs, store: &Store) -> Result<()> {
    for name in &args.packages {
        uninstall_one(name, args.purge, store)?;
    }
    Ok(())
}

fn uninstall_one(name: &str, purge: bool, store: &Store) -> Result<()> {
    if !store.is_installed(name) {
        output::warn(&format!("{name} is not installed"));
        return Ok(());
    }

    output::step(&format!("Uninstalling {name}"));

    let version = store
        .current_version(name)
        .unwrap_or_else(|| "unknown".to_owned());

    // Load manifest to know which bins to remove.
    if let Ok(manifest) = store.load_installed_manifest(name, &version) {
        let bin_dir = store.bin_dir();
        for entry in &manifest.activation.bins {
            let shim = entry.shim_name();
            remove_shim(shim, &bin_dir);
        }
    }

    // Remove `current` link.
    let current = store.current_link(name);
    #[cfg(unix)]
    let _ = std::fs::remove_file(&current);
    #[cfg(windows)]
    let _ = std::fs::remove_dir(&current);

    // Remove version directory.
    let version_dir = store.version_dir(name, &version);
    if version_dir.exists() {
        std::fs::remove_dir_all(&version_dir)?;
    }

    // Optionally remove persistent data.
    if purge {
        let persist_dir = store.root.join("persist").join(name);
        if persist_dir.exists() {
            std::fs::remove_dir_all(&persist_dir)?;
            output::info(&format!("removed persist data for {name}"));
        }
    }

    // If the pkg dir is now empty (no other versions), remove it too.
    let pkg_dir = store.pkg_dir(name);
    if pkg_dir.exists() {
        if std::fs::read_dir(&pkg_dir)?.next().is_none() {
            let _ = std::fs::remove_dir(&pkg_dir);
        }
    }

    output::success(&format!("Uninstalled {name}"));
    Ok(())
}

fn remove_shim(name: &str, bin_dir: &std::path::Path) {
    #[cfg(unix)]
    let _ = std::fs::remove_file(bin_dir.join(name));

    #[cfg(windows)]
    {
        let _ = std::fs::remove_file(bin_dir.join(format!("{name}.cmd")));
        let _ = std::fs::remove_file(bin_dir.join(format!("{name}.ps1")));
    }
}
