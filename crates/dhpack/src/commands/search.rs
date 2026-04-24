//! `dhpack search` — search for packages across buckets.

use anyhow::Result;
use clap::Args;
use dhpack_core::{registry::Registry, store::Store};

use crate::output;

#[derive(Args)]
pub struct SearchArgs {
    /// Search query (substring or regex).
    query: String,

    /// Output as JSON.
    #[arg(long)]
    json: bool,
}

pub async fn run(args: SearchArgs, store: &Store) -> Result<()> {
    let registry = Registry::from_store(store)?;
    let results = registry.search(&args.query)?;

    if results.is_empty() {
        output::info(&format!("No packages matching '{}'", args.query));
        return Ok(());
    }

    if args.json {
        let json: Vec<_> = results
            .iter()
            .map(|(bucket, m)| {
                serde_json::json!({
                    "bucket": bucket,
                    "name": m.name,
                    "version": m.version,
                    "description": m.description,
                    "homepage": m.homepage,
                })
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&json)?);
    } else {
        for (bucket, m) in &results {
            println!(
                "{}/{}\t{}\t{}",
                bucket, m.name, m.version, m.description
            );
        }
    }

    Ok(())
}
