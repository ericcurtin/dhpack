mod commands;
mod output;

use anyhow::Result;
use clap::{Parser, Subcommand};
use tracing_subscriber::EnvFilter;

#[derive(Parser)]
#[command(
    name = "dhpack",
    version,
    about = "A cross-platform package manager backed by Docker Hub OCI registries",
    long_about = None,
    arg_required_else_help = true,
)]
struct Cli {
    /// Increase verbosity (-v = debug, -vv = trace).
    #[arg(short, long, action = clap::ArgAction::Count, global = true)]
    verbose: u8,

    /// Suppress all output except errors.
    #[arg(short, long, global = true)]
    quiet: bool,

    /// Override the dhpack home directory (default: ~/.dhpack).
    #[arg(long, env = "DHPACK_HOME", global = true)]
    home: Option<std::path::PathBuf>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Install one or more packages.
    Install(commands::install::InstallArgs),

    /// Uninstall one or more packages.
    Uninstall(commands::uninstall::UninstallArgs),

    /// Upgrade installed packages.
    Upgrade(commands::upgrade::UpgradeArgs),

    /// Search for packages.
    Search(commands::search::SearchArgs),

    /// Show package information.
    Info(commands::info::InfoArgs),

    /// List installed packages.
    List(commands::list::ListArgs),

    /// Tap a formula repository, or list installed taps with no arguments.
    Tap(commands::tap::TapArgs),

    /// Remove an installed tap.
    Untap(commands::untap::UntapArgs),

    /// Show the install path for a package.
    Prefix(commands::prefix::PrefixArgs),

    /// Show which package provides a command.
    Which(commands::which::WhichArgs),

    /// Remove old package versions and stale cache.
    Cleanup(commands::cleanup::CleanupArgs),

    /// Diagnose common configuration problems.
    Doctor(commands::doctor::DoctorArgs),
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    // Set up logging.
    let level = match cli.verbose {
        0 if cli.quiet => "error",
        0 => "warn",
        1 => "debug",
        _ => "trace",
    };
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(level)),
        )
        .with_writer(std::io::stderr)
        .compact()
        .init();

    let home = cli.home.unwrap_or_else(dhpack_core::store::Store::default_root);
    let store = dhpack_core::store::Store::open(home)?;

    match cli.command {
        Commands::Install(args) => commands::install::run(args, &store).await,
        Commands::Uninstall(args) => commands::uninstall::run(args, &store).await,
        Commands::Upgrade(args) => commands::upgrade::run(args, &store).await,
        Commands::Search(args) => commands::search::run(args, &store).await,
        Commands::Info(args) => commands::info::run(args, &store).await,
        Commands::List(args) => commands::list::run(args, &store).await,
        Commands::Tap(args) => commands::tap::run(args, &store).await,
        Commands::Untap(args) => commands::untap::run(args, &store),
        Commands::Prefix(args) => commands::prefix::run(args, &store).await,
        Commands::Which(args) => commands::which::run(args, &store).await,
        Commands::Cleanup(args) => commands::cleanup::run(args, &store).await,
        Commands::Doctor(args) => commands::doctor::run(args, &store).await,
    }
}
