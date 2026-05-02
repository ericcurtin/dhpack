//! `dhpack untap` — remove an installed tap.

use anyhow::Result;
use clap::Args;
use dhpack_core::store::Store;

use crate::output;

#[derive(Args)]
pub struct UntapArgs {
    /// Name of the tap to remove.
    name: String,
}

pub fn run(args: UntapArgs, store: &Store) -> Result<()> {
    let tap_dir = store.taps_dir().join(&args.name);
    if !tap_dir.exists() {
        output::warn(&format!("tap '{}' is not installed", args.name));
        return Ok(());
    }
    std::fs::remove_dir_all(&tap_dir)?;
    output::success(&format!("Untapped '{}'", args.name));
    Ok(())
}
