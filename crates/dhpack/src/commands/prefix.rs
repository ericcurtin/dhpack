//! `dhpack prefix` — print the install prefix of a package.

use anyhow::Result;
use clap::Args;
use dhpack_core::store::Store;

#[derive(Args)]
pub struct PrefixArgs {
    /// Package name.
    package: String,
}

pub async fn run(args: PrefixArgs, store: &Store) -> Result<()> {
    anyhow::ensure!(
        store.is_installed(&args.package),
        "{} is not installed",
        args.package
    );
    println!("{}", store.current_link(&args.package).display());
    Ok(())
}
