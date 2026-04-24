//! `dhpack which` — show the resolved path for a shim.

use anyhow::Result;
use clap::Args;
use dhpack_core::store::Store;

#[derive(Args)]
pub struct WhichArgs {
    /// Command name.
    command: String,
}

pub async fn run(args: WhichArgs, store: &Store) -> Result<()> {
    let bin_dir = store.bin_dir();

    #[cfg(unix)]
    {
        let shim = bin_dir.join(&args.command);
        if shim.exists() {
            // Resolve symlink to real path.
            let real = std::fs::read_link(&shim).unwrap_or(shim);
            println!("{}", real.display());
            return Ok(());
        }
    }

    #[cfg(windows)]
    {
        let shim = bin_dir.join(format!("{}.cmd", args.command));
        if shim.exists() {
            println!("{}", shim.display());
            return Ok(());
        }
    }

    anyhow::bail!("'{}' not found in dhpack bin directory", args.command);
}
