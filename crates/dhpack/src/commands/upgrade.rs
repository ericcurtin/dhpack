//! `dhpack upgrade` — upgrade installed packages.

use anyhow::Result;
use clap::Args;
use dhpack_core::{manifest::DepRef, platform::Target, registry::Registry, store::Store};

use crate::output;

#[derive(Args)]
pub struct UpgradeArgs {
    /// Package(s) to upgrade.  If omitted, upgrade all installed packages.
    packages: Vec<String>,

    /// Target platform triple (default: host).
    #[arg(long)]
    target: Option<String>,

    /// Registry credentials: `username:password`.
    #[arg(long, env = "DHPACK_REGISTRY_AUTH")]
    auth: Option<String>,
}

pub async fn run(args: UpgradeArgs, store: &Store) -> Result<()> {
    let registry = Registry::from_store(store)?;
    let _target = match &args.target {
        Some(t) => Target::parse(t)?,
        None => Target::host(),
    };

    let to_upgrade: Vec<String> = if args.packages.is_empty() {
        store
            .installed_packages()?
            .into_iter()
            .map(|p| p.name)
            .collect()
    } else {
        args.packages.clone()
    };

    if to_upgrade.is_empty() {
        output::info("No packages installed.");
        return Ok(());
    }

    let mut upgraded = 0usize;
    let mut up_to_date = 0usize;

    for name in &to_upgrade {
        let dep = DepRef::parse(name)?;
        let (_bucket, manifest) = match registry.find(&dep) {
            Ok(r) => r,
            Err(e) => {
                output::warn(&format!("skipping {name}: {e}"));
                continue;
            }
        };

        let current = store.current_version(name);
        if current.as_deref() == Some(&manifest.version) {
            output::info(&format!("{name} {} is already up to date", manifest.version));
            up_to_date += 1;
            continue;
        }

        output::step(&format!(
            "Upgrading {name}: {} → {}",
            current.as_deref().unwrap_or("?"),
            manifest.version
        ));

        // Delegate to install logic.
        let install_args = super::install::InstallArgs {
            packages: vec![name.clone()],
            force: true,
            target: args.target.clone(),
            auth: args.auth.clone(),
        };
        super::install::run(install_args, store).await?;
        upgraded += 1;
    }

    output::success(&format!(
        "Upgraded {upgraded} package(s), {up_to_date} already up to date."
    ));
    Ok(())
}
