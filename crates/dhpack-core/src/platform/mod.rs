//! Platform / target-triple detection and normalization.
//!
//! dhpack uses a simplified `<arch>-<os>` key space:
//!
//! | Key                | Meaning                          |
//! |--------------------|----------------------------------|
//! | `x86_64-linux`     | AMD64 Linux                      |
//! | `aarch64-linux`    | ARM64 Linux                      |
//! | `x86_64-macos`     | AMD64 macOS (Intel)              |
//! | `aarch64-macos`    | ARM64 macOS (Apple Silicon)      |
//! | `x86_64-windows`   | AMD64 Windows (native)           |
//! | `aarch64-windows`  | ARM64 Windows (native)           |

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Arch {
    X86_64,
    Aarch64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Os {
    Linux,
    Macos,
    Windows,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Target {
    pub arch: Arch,
    pub os: Os,
}

impl Target {
    pub fn new(arch: Arch, os: Os) -> Self {
        Self { arch, os }
    }

    /// Detect the current host target at runtime.
    pub fn host() -> Self {
        let arch = if cfg!(target_arch = "x86_64") {
            Arch::X86_64
        } else if cfg!(target_arch = "aarch64") {
            Arch::Aarch64
        } else {
            panic!("unsupported host architecture")
        };

        let os = if cfg!(target_os = "linux") {
            Os::Linux
        } else if cfg!(target_os = "macos") {
            Os::Macos
        } else if cfg!(target_os = "windows") {
            Os::Windows
        } else {
            panic!("unsupported host OS")
        };

        Self { arch, os }
    }

    /// Parse a `<arch>-<os>` triple string.
    pub fn parse(s: &str) -> crate::Result<Self> {
        let (arch_s, os_s) = s
            .split_once('-')
            .ok_or_else(|| anyhow::anyhow!("invalid target triple: {s}"))?;

        let arch = match arch_s {
            "x86_64" | "amd64" | "x64" => Arch::X86_64,
            "aarch64" | "arm64" => Arch::Aarch64,
            other => anyhow::bail!("unknown arch: {other}"),
        };

        let os = match os_s {
            "linux" => Os::Linux,
            "macos" | "darwin" | "osx" => Os::Macos,
            "windows" | "win" | "win64" | "win32" => Os::Windows,
            other => anyhow::bail!("unknown OS: {other}"),
        };

        Ok(Self { arch, os })
    }

    /// Canonical string used as manifest arch key.
    pub fn as_str(&self) -> &'static str {
        match (self.arch, self.os) {
            (Arch::X86_64, Os::Linux) => "x86_64-linux",
            (Arch::Aarch64, Os::Linux) => "aarch64-linux",
            (Arch::X86_64, Os::Macos) => "x86_64-macos",
            (Arch::Aarch64, Os::Macos) => "aarch64-macos",
            (Arch::X86_64, Os::Windows) => "x86_64-windows",
            (Arch::Aarch64, Os::Windows) => "aarch64-windows",
        }
    }

    /// OCI platform string (`os/arch`) used in multi-platform manifests.
    pub fn oci_platform(&self) -> String {
        let os = match self.os {
            Os::Linux => "linux",
            Os::Macos => "darwin",
            Os::Windows => "windows",
        };
        let arch = match self.arch {
            Arch::X86_64 => "amd64",
            Arch::Aarch64 => "arm64",
        };
        format!("{os}/{arch}")
    }

    /// Whether this target uses Windows-style path separators and `.exe`.
    pub fn is_windows(&self) -> bool {
        self.os == Os::Windows
    }

    /// Append `.exe` on Windows, leaving other paths unchanged.
    pub fn exe_suffix(&self) -> &'static str {
        if self.is_windows() { ".exe" } else { "" }
    }
}

impl fmt::Display for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_target_is_valid() {
        let t = Target::host();
        let s = t.as_str();
        assert!(Target::parse(s).is_ok());
    }

    #[test]
    fn parse_variants() {
        assert_eq!(Target::parse("amd64-linux").unwrap(), Target::new(Arch::X86_64, Os::Linux));
        assert_eq!(Target::parse("arm64-macos").unwrap(), Target::new(Arch::Aarch64, Os::Macos));
        assert_eq!(Target::parse("x86_64-windows").unwrap(), Target::new(Arch::X86_64, Os::Windows));
    }
}
