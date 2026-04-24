//! `dhpack info` — show detailed package information.

use anyhow::Result;
use clap::Args;
use dhpack_core::{manifest::DepRef, registry::Registry, store::Store};



#[derive(Args)]
pub struct InfoArgs {
    /// Package name.
    package: String,

    /// Output as JSON.
    #[arg(long)]
    json: bool,
}

pub async fn run(args: InfoArgs, store: &Store) -> Result<()> {
    let registry = Registry::from_store(store)?;
    let dep = DepRef::parse(&args.package)?;
    let (bucket, manifest) = registry.find(&dep)?;

    let installed_version = store.current_version(&manifest.name);
    let is_installed = installed_version.is_some();

    if args.json {
        let v = serde_json::json!({
            "bucket": bucket,
            "name": manifest.name,
            "version": manifest.version,
            "description": manifest.description,
            "homepage": manifest.homepage,
            "license": manifest.license,
            "oci_ref": manifest.oci_ref(),
            "depends": manifest.depends,
            "installed": is_installed,
            "installed_version": installed_version,
        });
        println!("{}", serde_json::to_string_pretty(&v)?);
        return Ok(());
    }

    println!("==> {}/{} {}", bucket, manifest.name, manifest.version);
    println!("{}", manifest.description);
    println!();
    println!("Homepage: {}", manifest.homepage);
    println!("License:  {}", manifest.license);
    println!("Source:   {}", manifest.oci_ref());

    if !manifest.depends.is_empty() {
        println!("Depends:  {}", manifest.depends.join(", "));
    }

    if let Some(v) = installed_version {
        println!();
        if v == manifest.version {
            println!("Status: installed (up to date)");
        } else {
            println!("Status: installed ({v}) — upgrade available ({})", manifest.version);
        }
    } else {
        println!();
        println!("Status: not installed");
    }

    Ok(())
}
