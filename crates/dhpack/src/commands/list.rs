//! `dhpack list` — list installed packages.

use anyhow::Result;
use clap::Args;
use dhpack_core::store::Store;

#[derive(Args)]
pub struct ListArgs {
    /// Output as JSON.
    #[arg(long)]
    json: bool,
}

pub async fn run(args: ListArgs, store: &Store) -> Result<()> {
    let pkgs = store.installed_packages()?;

    if pkgs.is_empty() {
        eprintln!("No packages installed.");
        return Ok(());
    }

    if args.json {
        let v: Vec<_> = pkgs
            .iter()
            .map(|p| {
                serde_json::json!({
                    "name": p.name,
                    "version": p.version,
                    "bucket": p.receipt.as_ref().and_then(|r| r.bucket.as_deref()),
                    "target": p.receipt.as_ref().map(|r| r.target.as_str()),
                    "installed_at": p.receipt.as_ref().map(|r| r.installed_at.as_str()),
                })
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&v)?);
    } else {
        let max_name = pkgs.iter().map(|p| p.name.len()).max().unwrap_or(4);
        println!("{:<width$}  {}", "Name", "Version", width = max_name);
        println!("{}", "-".repeat(max_name + 12));
        for p in &pkgs {
            println!("{:<width$}  {}", p.name, p.version, width = max_name);
        }
    }

    Ok(())
}
