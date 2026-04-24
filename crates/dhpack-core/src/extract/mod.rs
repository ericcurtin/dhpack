//! Archive extraction — handles `.tar.gz`, `.tar.xz`, `.tar.zst`, `.zip`
//! and plain files.

use std::path::Path;

use crate::Result;

/// Extract `archive_path` into `dest_dir`.
///
/// The format is detected by file extension.  After extraction the contents
/// are placed directly inside `dest_dir` (i.e. no extra wrapping directory is
/// created unless the archive itself contains one).
pub fn extract(archive_path: &Path, dest_dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dest_dir)?;

    let name = archive_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");

    if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
        extract_tar_gz(archive_path, dest_dir)
    } else if name.ends_with(".tar.xz") || name.ends_with(".txz") {
        extract_tar_xz(archive_path, dest_dir)
    } else if name.ends_with(".tar.zst") || name.ends_with(".tar.zstd") {
        extract_tar_zst(archive_path, dest_dir)
    } else if name.ends_with(".tar.bz2") || name.ends_with(".tbz2") {
        extract_tar_bz2(archive_path, dest_dir)
    } else if name.ends_with(".tar") {
        extract_tar(archive_path, dest_dir)
    } else if name.ends_with(".zip") {
        extract_zip(archive_path, dest_dir)
    } else {
        // Treat as a plain binary — copy it directly.
        let dest = dest_dir.join(name);
        std::fs::copy(archive_path, &dest)?;
        #[cfg(unix)]
        set_executable(&dest)?;
        Ok(())
    }
}

fn extract_tar_gz(src: &Path, dest: &Path) -> Result<()> {
    let file = std::fs::File::open(src)?;
    let gz = flate2::read::GzDecoder::new(file);
    let mut archive = tar::Archive::new(gz);
    archive.set_preserve_permissions(true);
    archive.unpack(dest)?;
    Ok(())
}

fn extract_tar_xz(src: &Path, dest: &Path) -> Result<()> {
    let file = std::fs::File::open(src)?;
    let xz = xz2::read::XzDecoder::new(file);
    let mut archive = tar::Archive::new(xz);
    archive.set_preserve_permissions(true);
    archive.unpack(dest)?;
    Ok(())
}

fn extract_tar_zst(src: &Path, dest: &Path) -> Result<()> {
    let file = std::fs::File::open(src)?;
    let zstd = zstd::stream::Decoder::new(file)?;
    let mut archive = tar::Archive::new(zstd);
    archive.set_preserve_permissions(true);
    archive.unpack(dest)?;
    Ok(())
}

fn extract_tar_bz2(src: &Path, dest: &Path) -> Result<()> {
    use bzip2::read::BzDecoder;
    let file = std::fs::File::open(src)?;
    let bz2 = BzDecoder::new(file);
    let mut archive = tar::Archive::new(bz2);
    archive.set_preserve_permissions(true);
    archive.unpack(dest)?;
    Ok(())
}

fn extract_tar(src: &Path, dest: &Path) -> Result<()> {
    let file = std::fs::File::open(src)?;
    let mut archive = tar::Archive::new(file);
    archive.set_preserve_permissions(true);
    archive.unpack(dest)?;
    Ok(())
}

fn extract_zip(src: &Path, dest: &Path) -> Result<()> {
    let file = std::fs::File::open(src)?;
    let mut archive = zip::ZipArchive::new(file)?;
    archive.extract(dest)?;
    Ok(())
}

#[cfg(unix)]
fn set_executable(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mut perms = std::fs::metadata(path)?.permissions();
    let mode = perms.mode();
    perms.set_mode(mode | 0o111);
    std::fs::set_permissions(path, perms)?;
    Ok(())
}

/// Strip a single top-level directory from an extraction if the archive
/// contains exactly one top-level directory (common pattern: `foo-1.2.3/`).
///
/// Moves contents of that directory up into `dir`, then removes the now-empty
/// directory.
pub fn strip_top_level_dir(dir: &Path) -> Result<()> {
    let entries: Vec<_> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok())
        .collect();

    if entries.len() == 1 && entries[0].path().is_dir() {
        let top = entries[0].path();
        // Move all children of `top` into `dir`.
        for child in std::fs::read_dir(&top)? {
            let child = child?;
            let dest = dir.join(child.file_name());
            std::fs::rename(child.path(), dest)?;
        }
        std::fs::remove_dir(&top)?;
    }

    Ok(())
}
