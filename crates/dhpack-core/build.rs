//! Build script for dhpack-core.
//!
//! Compiles the Go cgo shared library (`liboci_transport`) and emits the
//! linker directives that tell rustc how to link against it.
//!
//! The library is built into `$OUT_DIR/` so that every Cargo build variant
//! (debug, release, cross) gets its own copy.

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());

    // Path to the Go module root (two levels up from this crate).
    let go_src = manifest_dir
        .parent() // crates/
        .unwrap()
        .parent() // dhpack root
        .unwrap()
        .join("oci-transport");

    // Determine the correct shared-library name and build-mode flag per OS.
    let (lib_name, lib_file) = if cfg!(target_os = "windows") {
        ("oci_transport", "oci_transport.dll")
    } else if cfg!(target_os = "macos") {
        ("oci_transport", "liboci_transport.dylib")
    } else {
        ("oci_transport", "liboci_transport.so")
    };

    let lib_out = out_dir.join(lib_file);

    build_go_lib(&go_src, &lib_out);

    // Tell cargo where to find the library at link time.
    println!("cargo:rustc-link-search=native={}", out_dir.display());
    println!("cargo:rustc-link-lib=dylib={lib_name}");

    // Re-run this script when any Go source file changes.
    println!("cargo:rerun-if-changed={}", go_src.join("lib/lib.go").display());
    println!("cargo:rerun-if-changed={}", go_src.join("go.mod").display());
    println!("cargo:rerun-if-changed=build.rs");
}

fn build_go_lib(go_src: &Path, out: &Path) {
    // Resolve the GOARCH that matches the current Rust target.
    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();

    let goarch = match target_arch.as_str() {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        other => panic!("unsupported target arch for Go cross-compile: {other}"),
    };
    let goos = match target_os.as_str() {
        "linux" => "linux",
        "macos" => "darwin",
        "windows" => "windows",
        other => panic!("unsupported target OS for Go cross-compile: {other}"),
    };

    let status = Command::new("go")
        .args(["build", "-buildmode=c-shared", "-o"])
        .arg(out)
        .arg("./lib/")
        .current_dir(go_src)
        .env("GOARCH", goarch)
        .env("GOOS", goos)
        // CGO must be enabled for c-shared builds.
        .env("CGO_ENABLED", "1")
        .status()
        .expect("failed to invoke `go build` — is Go installed?");

    assert!(
        status.success(),
        "go build -buildmode=c-shared failed (exit: {status})"
    );
}
