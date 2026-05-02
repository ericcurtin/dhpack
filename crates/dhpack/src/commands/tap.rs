//! `dhpack tap` — manage taps (package repositories).
//!
//! With no arguments, lists all installed taps.
//! With a name (and optional URL), adds a tap.

use anyhow::Result;
use clap::Args;
use dhpack_core::{registry::KnownBuckets, store::Store};

use crate::output;

#[derive(Args)]
#[command(
    about = "Tap a formula repository, or list installed taps with no arguments.",
    long_about = "Tap a formula repository. If no arguments are provided, list all installed taps.\n\
                  \n\
                  With URL unspecified, tap a repository from the known-taps list using the\n\
                  given name. With URL specified, tap a repository from anywhere using any\n\
                  transport that git(1) handles (HTTPS, SSH, etc.) or an OCI reference."
)]
pub struct TapArgs {
    /// Tap name to add. If omitted, lists all installed taps.
    name: Option<String>,

    /// Git URL or OCI image reference of the tap.
    /// If omitted, dhpack looks up `name` in the known-taps list.
    url: Option<String>,

    /// List official well-known taps.
    #[arg(long)]
    list_official: bool,
}

pub async fn run(args: TapArgs, store: &Store) -> Result<()> {
    if args.list_official {
        return list_official();
    }

    match args.name {
        None => list(store),
        Some(name) => add(name, args.url, store).await,
    }
}

async fn add(name: String, url: Option<String>, store: &Store) -> Result<()> {
    let source = if let Some(s) = url {
        s
    } else {
        let known = KnownBuckets::builtin();
        known
            .buckets
            .get(&name)
            .and_then(|b| b.git.clone().or_else(|| b.oci.clone()))
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "unknown tap '{}'. Provide a URL, or run `dhpack tap --list-official`.",
                    name
                )
            })?
    };

    let tap_dir = store.taps_dir().join(&name);

    if tap_dir.exists() {
        output::warn(&format!(
            "tap '{}' already exists at {}",
            name,
            tap_dir.display()
        ));
        return Ok(());
    }

    output::step(&format!("Tapping '{}' from {source}", name));

    if source.starts_with("docker.io")
        || source.starts_with("ghcr.io")
        || source.contains('@')
        || source.contains(':')
    {
        pull_oci_tap(&source, &tap_dir)?;
    } else {
        git_clone(&source, &tap_dir)?;
    }

    output::success(&format!("Tapped '{}'", name));
    Ok(())
}

fn list(store: &Store) -> Result<()> {
    let dir = store.taps_dir();
    if !dir.exists() {
        println!("No taps installed.");
        return Ok(());
    }
    let mut entries: Vec<_> = std::fs::read_dir(&dir)?
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir())
        .collect();
    entries.sort_by_key(|e| e.file_name());
    if entries.is_empty() {
        println!("No taps installed.");
    } else {
        for entry in &entries {
            println!("{}", entry.file_name().to_string_lossy());
        }
    }
    Ok(())
}

fn list_official() -> Result<()> {
    let known = KnownBuckets::builtin();
    let mut names: Vec<_> = known.buckets.keys().collect();
    names.sort();
    println!("{:<20}  {}", "Name", "Description");
    println!("{}", "-".repeat(60));
    for name in names {
        let b = &known.buckets[name];
        println!("{:<20}  {}", name, b.description);
    }
    Ok(())
}

fn pull_oci_tap(reference: &str, dest: &std::path::Path) -> Result<()> {
    std::fs::create_dir_all(dest)?;
    dhpack_core::transport::pull(reference, dest, None, None)?;
    Ok(())
}

fn git_clone(url: &str, dest: &std::path::Path) -> Result<()> {
    let status = std::process::Command::new("git")
        .args(["clone", "--depth=1", url, &dest.to_string_lossy()])
        .status()?;
    anyhow::ensure!(status.success(), "git clone failed for {url}");
    Ok(())
}
