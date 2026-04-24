# dhpack

A cross-platform package manager backed by Docker Hub OCI registries.

dhpack takes the best ideas from [Homebrew](https://brew.sh) and [Scoop](https://scoop.sh) and combines them with the OCI distribution ecosystem. Packages are stored as OCI artifacts on any compliant registry — Docker Hub by default — so there is no separate CDN to operate. OCI content addressing means every installed version is pinned to an immutable digest.

**Supported platforms:** `x86_64` and `aarch64` on Linux, macOS, and Windows.

## How it works

dhpack ships as one executable (`dhpack`) linked against one shared library (`liboci_transport`):

The Go library uses the same registry client as [moby](https://github.com/moby/moby) and [containerd](https://github.com/containerd/containerd) (`github.com/containerd/containerd/v2/core/remotes/docker`), giving dhpack full compatibility with Docker Hub, GHCR, and any OCI-compliant registry without reimplementing auth token handling, multi-platform manifest selection, or chunked layer streaming.

## Store layout

Everything lives under `~/.dhpack/` (overridable with `--home` or `$DHPACK_HOME`):

```
~/.dhpack/
├── bin/                    shims and symlinks — add this to PATH
├── pkgs/
│   └── <name>/
│       ├── <version>/      extracted package tree
│       │   ├── .dhpack/
│       │   │   ├── manifest.toml   manifest snapshot at install time
│       │   │   └── receipt.json    install metadata (target, bucket, digest)
│       │   └── ...         package files
│       └── current         symlink (Unix) / junction (Windows) → active version
├── buckets/
│   └── <bucket-name>/      Git-cloned or OCI-pulled manifests
│       └── <name>.toml
├── cache/                  downloaded OCI blobs
└── config.toml             user configuration
```

Upgrading a package atomically rewrites the `current` link so tools that follow it always see a consistent view.

## Commands

```
dhpack install <pkg>...          Install packages
dhpack uninstall <pkg>...        Remove packages
dhpack upgrade [<pkg>...]        Upgrade one or all packages
dhpack search <query>            Search across all buckets
dhpack info <pkg>                Show package details
dhpack list                      List installed packages
dhpack prefix <pkg>              Print the install prefix
dhpack which <cmd>               Resolve a shim to its real path
dhpack cleanup [--prune-cache]   Remove old versions and stale cache
dhpack doctor                    Diagnose configuration problems

dhpack bucket add <name> [url]   Add a bucket
dhpack bucket remove <name>      Remove a bucket
dhpack bucket list               List configured buckets
dhpack bucket known              Show well-known official buckets
```

Global flags available on every subcommand:

```
--home <PATH>    Override ~/.dhpack  [$DHPACK_HOME]
-v / -vv         Debug / trace logging
-q               Quiet (errors only)
```

## Packages (manifests)

A manifest is a TOML file stored in a bucket. The `[source]` block points to an OCI image; per-architecture `[arch.*]` tables declare which files to expose as shims.

```toml
name        = "ripgrep"
version     = "14.1.1"
description = "A line-oriented search tool that recursively searches directories for a regex pattern."
homepage    = "https://github.com/BurntSushi/ripgrep"
license     = "MIT OR Unlicense"

[source]
registry = "docker.io"        # default — can be ghcr.io, registry.example.com, etc.
image    = "dhpack/ripgrep"   # tag defaults to version; set digest for immutable pins

[arch.x86_64-linux]
bins = ["rg"]

[arch.aarch64-linux]
bins = ["rg"]

[arch.x86_64-macos]
bins = ["rg"]

[arch.aarch64-macos]
bins = ["rg"]

[arch.x86_64-windows]
bins = ["rg.exe"]

[arch.aarch64-windows]
bins = ["rg.exe"]

[checkver]
github = "BurntSushi/ripgrep"   # used by automated version-bump tooling
```

### Manifest fields

| Field | Required | Description |
|---|---|---|
| `name` | yes | Package name (lower-kebab-case) |
| `version` | yes | Version string (SemVer or opaque) |
| `description` | yes | Short description |
| `homepage` | yes | Upstream project URL |
| `license` | yes | SPDX expression |
| `[source]` | yes | OCI image coordinates |
| `depends` | no | Runtime dependencies: `["curl", "main/git@>=2.40"]` |
| `suggests` | no | Optional recommendations shown after install |
| `[arch.<triple>]` | no | Per-architecture activation overrides |
| `bins` | no | Relative paths to expose as shims |
| `env_add_path` | no | Sub-directories to prepend to `PATH` |
| `env_set` | no | Environment variables to set |
| `shortcuts` | no | Start-menu / Applications shortcuts (Windows / macOS) |
| `pre_install` | no | Script lines run before activation |
| `post_install` | no | Script lines run after activation |
| `persist` | no | Files/dirs to preserve across upgrades |
| `[checkver]` | no | Version-checking strategy for automated bumps |

Supported `[arch.*]` triples: `x86_64-linux`, `aarch64-linux`, `x86_64-macos`, `aarch64-macos`, `x86_64-windows`, `aarch64-windows`.

Pinning to an exact content address:

```toml
[source]
image  = "dhpack/ripgrep"
digest = "sha256:a3f1..."   # takes precedence over tag
```

### Aliased and argument-carrying bins

```toml
# Simple
bins = ["rg"]

# Aliased
bins = [{ path = "rg", alias = "ripgrep" }]

# With default args
bins = [{ path = "rg", alias = "rg-json", args = ["--json"] }]
```

## Buckets

A *bucket* is a collection of manifests — the dhpack equivalent of a Homebrew tap or a Scoop bucket. Buckets can be backed by a Git repository or by an OCI artifact.

```sh
# Add a well-known bucket by name
dhpack bucket add main

# Add a bucket from a Git URL
dhpack bucket add myorg https://github.com/myorg/dhpack-bucket

# Add a bucket from an OCI image
dhpack bucket add internal ghcr.io/myorg/dhpack-internal:latest
```

### Well-known buckets

| Name | Description |
|---|---|
| `main` | Curated cross-platform packages |
| `extras` | Extra packages not in main |
| `versions` | Older and pinned versions |
| `nightly` | Nightly / pre-release builds |

## Installation

### Prerequisites

- **Rust** ≥ 1.70 (`rustup` recommended)
- **Go** ≥ 1.21

### Build from source

```sh
git clone https://github.com/dhpack/dhpack
cd dhpack
make dist
```

Artifacts land in `build/`:

```
build/dhpack           # ~5 MB — the CLI
build/oci-transport    # ~12 MB — the OCI client subprocess
```

Both binaries must be on `PATH` or co-located in the same directory.

### Install to `~/.local/bin`

```sh
make install
```

The shared library is installed to `~/.local/lib/`. Make the dynamic linker aware of it:

```sh
# macOS
echo 'export DYLD_LIBRARY_PATH="$HOME/.local/lib:$DYLD_LIBRARY_PATH"' >> ~/.zshrc

# Linux
echo 'export LD_LIBRARY_PATH="$HOME/.local/lib:$LD_LIBRARY_PATH"' >> ~/.bashrc
# or add a file to /etc/ld.so.conf.d/ and run ldconfig
```

Then add `~/.dhpack/bin` (the shim directory) to your `PATH`:

```sh
# bash / zsh
echo 'export PATH="$HOME/.dhpack/bin:$PATH"' >> ~/.bashrc

# fish
fish_add_path ~/.dhpack/bin
```

On **Windows** (PowerShell), `dhpack doctor` will print the exact command.

### Cross-compile the shared library for all platforms

```sh
make oci-transport-all-platforms
```

This produces one shared library per platform in `build/`, suitable for embedding in release archives.

## Dependency resolution

Dependencies declared in `depends` are resolved with a depth-first topological sort (the same algorithm as Scoop's `Get-Dependency`). Circular dependencies are detected and reported as errors. Already-installed packages are skipped unless `--force` is passed.

```toml
# Example: a package that depends on curl
depends = ["curl", "main/git@>=2.40"]
```

The format for each entry is `[bucket/]name[@version-req]`.

## OCI transport library

The Go shared library (`liboci_transport`) exposes five C functions listed above. The Rust crate `dhpack-core` declares them as `extern "C"` and wraps them in a safe API in `crates/dhpack-core/src/transport/mod.rs`.

The library is compiled automatically during `cargo build` by `crates/dhpack-core/build.rs`, which invokes `go build -buildmode=c-shared`. No manual pre-build step is required unless you want to inspect the library independently.

The generated C header (`liboci_transport.h`) is placed alongside the library and can be used to call the transport functions from any C-compatible language.

## Development

```sh
make test     # cargo test + go test
make fmt      # cargo fmt + gofmt
make lint     # cargo clippy + go vet
make clean    # remove build artifacts
```

The Rust crate structure:

```
crates/
├── dhpack-core/
│   ├── build.rs        compiles liboci_transport via `go build -buildmode=c-shared`
│   └── src/
│       ├── transport/  unsafe FFI bindings + safe Rust wrapper
│       ├── manifest/   TOML manifest parsing
│       ├── resolve/    dependency resolution
│       ├── registry/   bucket management
│       ├── store/      ~/.dhpack store layout
│       ├── platform/   target-triple detection
│       └── extract/    archive extraction (tar.gz/xz/zst/zip)
└── dhpack/             Binary: CLI commands wired to dhpack-core
```

