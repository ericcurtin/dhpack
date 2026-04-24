//! `dhpack install` — install one or more packages.

use std::collections::HashSet;

use anyhow::Result;
use clap::Args;
use dhpack_core::{
    manifest::DepRef,
    platform::Target,
    registry::Registry,
    resolve,
    store::Store,
    transport,
};

use crate::output;

#[derive(Args)]
pub struct InstallArgs {
    /// Package(s) to install.  Format: `[bucket/]name[@version]`.
    #[arg(required = true)]
    pub packages: Vec<String>,

    /// Force reinstall even if already installed.
    #[arg(short, long)]
    pub force: bool,

    /// Target platform triple (default: host).  Example: `x86_64-linux`.
    #[arg(long)]
    pub target: Option<String>,

    /// Registry credentials: `username:password`.
    #[arg(long, env = "DHPACK_REGISTRY_AUTH")]
    pub auth: Option<String>,

}

pub async fn run(args: InstallArgs, store: &Store) -> Result<()> {
    let target = match &args.target {
        Some(t) => Target::parse(t)?,
        None => Target::host(),
    };

    let creds = parse_auth(args.auth.as_deref());
    let registry = Registry::from_store(store)?;

    // Parse requested packages into DepRefs.
    let roots: Vec<DepRef> = args
        .packages
        .iter()
        .map(|s| DepRef::parse(s))
        .collect::<Result<_>>()?;

    // Build set of already-installed packages (skip unless --force).
    let already_installed: HashSet<String> = if args.force {
        HashSet::new()
    } else {
        store
            .installed_packages()?
            .into_iter()
            .map(|p| p.name)
            .collect()
    };

    // Resolve transitive dependencies.
    let plan = resolve::resolve(&roots, &registry, &already_installed)?;

    if plan.steps.is_empty() {
        output::info("All requested packages are already installed. Use --force to reinstall.");
        return Ok(());
    }

    output::step(&format!(
        "Installing {} package(s):",
        plan.steps.len()
    ));
    for (bucket, m) in &plan.steps {
        let bucket_label = bucket.as_deref().unwrap_or("?");
        output::info(&format!("  {} {} (from {})", m.name, m.version, bucket_label));
    }

    let creds_ref = creds.as_ref().map(|(u, p)| (u.as_str(), p.as_str()));

    for (bucket, manifest) in &plan.steps {
        install_one(
            &manifest,
            bucket.as_deref(),
            store,
            &target,
            creds_ref,
        )?;
    }

    output::success("Done.");
    Ok(())
}

fn install_one(
    manifest: &dhpack_core::manifest::Manifest,
    bucket: Option<&str>,
    store: &Store,
    target: &Target,
    creds: Option<(&str, &str)>,
) -> Result<()> {
    output::step(&format!("Installing {} {}", manifest.name, manifest.version));

    let version_dir = store.version_dir(&manifest.name, &manifest.version);

    // Check if this version is already extracted (idempotent).
    if version_dir.exists() {
        output::info(&format!(
            "{} {} already extracted, re-linking",
            manifest.name, manifest.version
        ));
    } else {
        std::fs::create_dir_all(&version_dir)?;

        // Pull the OCI artifact via the linked Go library.
        output::info(&format!("Pulling {}", manifest.oci_ref()));
        let sp = output::spinner("Pulling OCI artifact...");
        transport::pull(
            &manifest.oci_ref(),
            &version_dir,
            Some(&target.oci_platform()),
            creds,
        )?;
        sp.finish_with_message("pulled");

        // Write install receipt.
        store.write_receipt(manifest, target, bucket)?;
    }

    // Update `current` symlink.
    store.set_current(&manifest.name, &manifest.version)?;

    // Activate: create shims / symlinks in ~/.dhpack/bin/.
    let activation = manifest.activation_for(target.as_str());
    activate_bins(manifest, activation, store, target)?;

    // Print caveats (post_install messages are run by a future hook system).
    for line in &manifest.post_install {
        output::info(line);
    }

    Ok(())
}

fn activate_bins(
    manifest: &dhpack_core::manifest::Manifest,
    activation: &dhpack_core::manifest::ActivationSpec,
    store: &Store,
    target: &Target,
) -> Result<()> {
    let current = store.current_link(&manifest.name);
    let bin_dir = store.bin_dir();
    std::fs::create_dir_all(&bin_dir)?;

    for entry in &activation.bins {
        let bin_path = current.join(entry.path());
        let shim_name = entry.shim_name();

        create_shim(&bin_path, shim_name, entry.extra_args(), &bin_dir, target)?;
    }

    Ok(())
}

fn create_shim(
    target_bin: &std::path::Path,
    shim_name: &str,
    _extra_args: &[String],
    bin_dir: &std::path::Path,
    _target: &Target,
) -> Result<()> {
    #[cfg(unix)]
    {
        let shim_path = bin_dir.join(shim_name);
        // Remove stale shim.
        let _ = std::fs::remove_file(&shim_path);
        std::os::unix::fs::symlink(target_bin, &shim_path)?;
        tracing::debug!("created shim {} -> {}", shim_path.display(), target_bin.display());
    }

    #[cfg(windows)]
    {
        // On Windows, write a .cmd wrapper and a .ps1 wrapper.
        let target_str = target_bin.to_string_lossy();
        let args_str = _extra_args.join(" ");

        let cmd_path = bin_dir.join(format!("{shim_name}.cmd"));
        std::fs::write(
            &cmd_path,
            format!("@\"{target_str}\" {args_str} %*\r\n"),
        )?;

        let ps1_path = bin_dir.join(format!("{shim_name}.ps1"));
        std::fs::write(
            &ps1_path,
            format!("& \"{target_str}\" {args_str} @args\r\n"),
        )?;
    }

    Ok(())
}

fn parse_auth(auth: Option<&str>) -> Option<(String, String)> {
    let s = auth?;
    let (user, pass) = s.split_once(':')?;
    Some((user.to_owned(), pass.to_owned()))
}
