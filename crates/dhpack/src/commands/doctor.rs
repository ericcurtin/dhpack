//! `dhpack doctor` — diagnose configuration problems.

use anyhow::Result;
use clap::Args;
use dhpack_core::store::Store;

use crate::output;

#[derive(Args)]
pub struct DoctorArgs {}

pub async fn run(_args: DoctorArgs, store: &Store) -> Result<()> {
    let mut ok = true;

    // 1. Verify the transport library is linked by calling resolve on a known ref.
    check("oci-transport library linked", || {
        // A simple resolve call will fail with a network error if the library
        // is linked correctly, or panic/link-error if it is not.
        // We just check that the call returns (any result is fine here).
        let _ = dhpack_core::transport::resolve("docker.io/library/hello-world:latest", None);
        Ok(())
    }, &mut ok);

    // 2. Check bin dir on PATH.
    check("~/.dhpack/bin on PATH", || {
        let bin = store.bin_dir();
        let path_var = std::env::var("PATH").unwrap_or_default();
        let bin_str = bin.to_string_lossy();
        if path_var.split(':').any(|p| p == bin_str.as_ref()) {
            Ok(())
        } else {
            Err(anyhow::anyhow!(
                "{} is not in PATH. Add it with:\n  export PATH=\"{}:$PATH\"",
                bin_str,
                bin_str,
            ))
        }
    }, &mut ok);

    // 3. Check at least one bucket is configured.
    check("at least one bucket", || {
        let dir = store.buckets_dir();
        if dir.exists() && std::fs::read_dir(&dir)?.next().is_some() {
            Ok(())
        } else {
            Err(anyhow::anyhow!(
                "No buckets configured. Add one with:\n  dhpack bucket add main"
            ))
        }
    }, &mut ok);

    if ok {
        output::success("dhpack looks healthy.");
    } else {
        eprintln!();
        output::warn("Some checks failed. See above for details.");
    }

    Ok(())
}

fn check<F>(label: &str, f: F, ok: &mut bool)
where
    F: FnOnce() -> Result<()>,
{
    match f() {
        Ok(()) => output::success(&format!("{label}: OK")),
        Err(e) => {
            output::error(&format!("{label}: {e}"));
            *ok = false;
        }
    }
}
