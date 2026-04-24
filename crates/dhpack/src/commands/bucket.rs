//! `dhpack bucket` — manage package buckets.

use anyhow::Result;
use clap::{Args, Subcommand};
use dhpack_core::{registry::KnownBuckets, store::Store};

use crate::output;

#[derive(Subcommand)]
pub enum BucketCommands {
    /// Add a bucket.
    Add(BucketAddArgs),
    /// Remove a bucket.
    Remove(BucketRemoveArgs),
    /// List configured buckets.
    List,
    /// Show well-known official buckets.
    Known,
}

#[derive(Args)]
pub struct BucketAddArgs {
    /// Bucket name.
    name: String,
    /// Git URL or OCI image reference of the bucket.
    /// If omitted, dhpack looks up `name` in the known-buckets list.
    source: Option<String>,
}

#[derive(Args)]
pub struct BucketRemoveArgs {
    /// Bucket name.
    name: String,
}

pub async fn run(cmd: BucketCommands, store: &Store) -> Result<()> {
    match cmd {
        BucketCommands::Add(args) => add(args, store).await,
        BucketCommands::Remove(args) => remove(args, store),
        BucketCommands::List => list(store),
        BucketCommands::Known => known(),
    }
}

async fn add(args: BucketAddArgs, store: &Store) -> Result<()> {
    let source = if let Some(s) = args.source {
        s
    } else {
        let known = KnownBuckets::builtin();
        known
            .buckets
            .get(&args.name)
            .and_then(|b| b.git.clone().or_else(|| b.oci.clone()))
            .ok_or_else(|| anyhow::anyhow!("unknown bucket '{}'. Provide a URL.", args.name))?
    };

    let bucket_dir = store.buckets_dir().join(&args.name);

    if bucket_dir.exists() {
        output::warn(&format!("bucket '{}' already exists at {}", args.name, bucket_dir.display()));
        return Ok(());
    }

    output::step(&format!("Adding bucket '{}' from {source}", args.name));

    if source.starts_with("docker.io")
        || source.starts_with("ghcr.io")
        || source.contains('@')
        || source.contains(':')
    {
        // OCI-backed bucket: pull the bucket artifact.
        pull_oci_bucket(&source, &bucket_dir)?;
    } else {
        // Git-backed bucket.
        git_clone(&source, &bucket_dir)?;
    }

    output::success(&format!("Added bucket '{}'", args.name));
    Ok(())
}

fn remove(args: BucketRemoveArgs, store: &Store) -> Result<()> {
    let bucket_dir = store.buckets_dir().join(&args.name);
    if !bucket_dir.exists() {
        output::warn(&format!("bucket '{}' is not installed", args.name));
        return Ok(());
    }
    std::fs::remove_dir_all(&bucket_dir)?;
    output::success(&format!("Removed bucket '{}'", args.name));
    Ok(())
}

fn list(store: &Store) -> Result<()> {
    let dir = store.buckets_dir();
    if !dir.exists() {
        println!("No buckets configured.");
        return Ok(());
    }
    let mut found = false;
    let mut entries: Vec<_> = std::fs::read_dir(&dir)?
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir())
        .collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in &entries {
        println!("{}", entry.file_name().to_string_lossy());
        found = true;
    }
    if !found {
        println!("No buckets configured.");
    }
    Ok(())
}

fn known() -> Result<()> {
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

fn pull_oci_bucket(reference: &str, dest: &std::path::Path) -> Result<()> {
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
