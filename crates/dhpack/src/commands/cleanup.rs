//! `dhpack cleanup` — remove old package versions and stale cache entries.

use anyhow::Result;
use clap::Args;
use dhpack_core::store::Store;

use crate::output;

#[derive(Args)]
pub struct CleanupArgs {
    /// Also prune the OCI blob cache.
    #[arg(long)]
    prune_cache: bool,

    /// Dry run — show what would be removed without actually removing it.
    #[arg(short = 'n', long)]
    dry_run: bool,
}

pub async fn run(args: CleanupArgs, store: &Store) -> Result<()> {
    let mut removed = 0usize;
    let pkgs_dir = store.pkgs_dir();

    if !pkgs_dir.exists() {
        output::info("Nothing to clean up.");
        return Ok(());
    }

    for pkg_entry in std::fs::read_dir(&pkgs_dir)? {
        let pkg_entry = pkg_entry?;
        let pkg_name = pkg_entry.file_name().to_string_lossy().into_owned();
        let current = store.current_version(&pkg_name);

        for ver_entry in std::fs::read_dir(pkg_entry.path())? {
            let ver_entry = ver_entry?;
            let ver_name = ver_entry.file_name().to_string_lossy().into_owned();

            // Skip the `current` symlink entry and the active version.
            if ver_name == "current" {
                continue;
            }
            if current.as_deref() == Some(&ver_name) {
                continue;
            }
            if ver_entry.path().is_dir() {
                output::info(&format!("  would remove: {}/{}", pkg_name, ver_name));
                if !args.dry_run {
                    std::fs::remove_dir_all(ver_entry.path())?;
                }
                removed += 1;
            }
        }
    }

    if args.prune_cache && !args.dry_run {
        let cache = store.cache_dir();
        if cache.exists() {
            std::fs::remove_dir_all(&cache)?;
            std::fs::create_dir_all(&cache)?;
            output::info("pruned OCI cache");
        }
    }

    if args.dry_run {
        output::info(&format!("Would remove {removed} old version(s). Re-run without --dry-run to apply."));
    } else {
        output::success(&format!("Removed {removed} old version(s)."));
    }

    Ok(())
}
