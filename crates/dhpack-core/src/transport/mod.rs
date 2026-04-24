//! OCI transport — direct FFI bindings to `liboci_transport`.
//!
//! The Go shared library is compiled by `build.rs` and linked at build time.
//! All OCI registry operations (pull, push, resolve, list-tags) are plain
//! function calls — no subprocess, no I/O serialization.
//!
//! # C ABI
//!
//! ```c
//! typedef struct {
//!     int   ok;
//!     char *digest;
//!     long  size;
//!     char *media_type;
//!     char *tags;    // double-NUL-terminated list of NUL-separated strings
//!     char *error;
//! } OciResult;
//!
//! OciResult oci_pull    (char *ref, char *dest, char *platform, char *user, char *pass);
//! OciResult oci_push    (char *ref, char *src,  char *platform, char *user, char *pass);
//! OciResult oci_resolve (char *ref, char *user, char *pass);
//! OciResult oci_list_tags(char *ref, char *user, char *pass);
//! void      oci_free    (OciResult);
//! ```

use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int, c_long};
use std::path::Path;

use crate::Result;

// ---------------------------------------------------------------------------
// Raw C types mirroring the Go-generated header
// ---------------------------------------------------------------------------

/// Mirror of the `OciResult` C struct produced by cgo.
///
/// All pointer fields are heap-allocated by Go with `C.CString` / `C.CBytes`
/// (which use `malloc`) and must be released by calling [`oci_free`].
#[repr(C)]
struct OciResult {
    ok: c_int,
    digest: *mut c_char,
    size: c_long,
    media_type: *mut c_char,
    /// Double-NUL-terminated, NUL-separated tag list.  NULL when not a
    /// list-tags result.
    tags: *mut c_char,
    error: *mut c_char,
}

// ---------------------------------------------------------------------------
// Raw FFI declarations
// ---------------------------------------------------------------------------

extern "C" {
    fn oci_pull(
        reference: *const c_char,
        dest: *const c_char,
        platform: *const c_char,
        username: *const c_char,
        password: *const c_char,
    ) -> OciResult;

    fn oci_push(
        reference: *const c_char,
        src: *const c_char,
        platform: *const c_char,
        username: *const c_char,
        password: *const c_char,
    ) -> OciResult;

    fn oci_resolve(
        reference: *const c_char,
        username: *const c_char,
        password: *const c_char,
    ) -> OciResult;

    fn oci_list_tags(
        reference: *const c_char,
        username: *const c_char,
        password: *const c_char,
    ) -> OciResult;

    fn oci_free(result: OciResult);
}

// ---------------------------------------------------------------------------
// Safe wrapper
// ---------------------------------------------------------------------------

/// Outcome of a successful OCI operation.
#[derive(Debug, Clone)]
pub struct OciOutcome {
    pub digest: String,
    pub size: i64,
    pub media_type: String,
}

/// Interpret an `OciResult` returned by the Go library, free its memory,
/// and return either an `OciOutcome` or an error string.
///
/// # Safety
/// Must be called at most once per `OciResult` (moves ownership).
unsafe fn consume(r: OciResult) -> Result<OciOutcome> {
    if r.ok == 0 {
        let msg = if r.error.is_null() {
            "unknown transport error".to_owned()
        } else {
            CStr::from_ptr(r.error).to_string_lossy().into_owned()
        };
        oci_free(r);
        return Err(anyhow::anyhow!("{msg}"));
    }

    let digest = ptr_to_string(r.digest);
    let media_type = ptr_to_string(r.media_type);
    let size = r.size as i64;

    oci_free(r);
    Ok(OciOutcome { digest, size, media_type })
}

/// Copy a C string pointer into an owned `String`, returning `""` for NULL.
///
/// # Safety
/// `ptr` must be NULL or point to a valid NUL-terminated C string.
unsafe fn ptr_to_string(ptr: *mut c_char) -> String {
    if ptr.is_null() {
        String::new()
    } else {
        CStr::from_ptr(ptr).to_string_lossy().into_owned()
    }
}

/// Convert an optional credential pair into a `CString`, returning a
/// `CString` of `""` when absent.
fn opt_cstr(s: Option<&str>) -> CString {
    CString::new(s.unwrap_or("")).expect("credential must not contain NUL bytes")
}

fn cstr(s: &str) -> CString {
    CString::new(s).expect("string must not contain NUL bytes")
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Pull an OCI artifact into `dest_dir`.
///
/// `platform` selects the manifest for multi-platform images, e.g.
/// `"linux/amd64"`.  Pass `None` to accept the first available manifest.
///
/// `creds` is an optional `(username, password)` pair for authenticated
/// registries.
pub fn pull(
    reference: &str,
    dest_dir: &Path,
    platform: Option<&str>,
    creds: Option<(&str, &str)>,
) -> Result<OciOutcome> {
    let c_ref = cstr(reference);
    let c_dest = cstr(&dest_dir.to_string_lossy());
    let c_platform = opt_cstr(platform);
    let c_user = opt_cstr(creds.map(|(u, _)| u));
    let c_pass = opt_cstr(creds.map(|(_, p)| p));

    let result = unsafe {
        oci_pull(
            c_ref.as_ptr(),
            c_dest.as_ptr(),
            c_platform.as_ptr(),
            c_user.as_ptr(),
            c_pass.as_ptr(),
        )
    };
    unsafe { consume(result) }
}

/// Push a directory as an OCI artifact.
pub fn push(
    reference: &str,
    src_dir: &Path,
    platform: Option<&str>,
    creds: Option<(&str, &str)>,
) -> Result<OciOutcome> {
    let c_ref = cstr(reference);
    let c_src = cstr(&src_dir.to_string_lossy());
    let c_platform = opt_cstr(platform);
    let c_user = opt_cstr(creds.map(|(u, _)| u));
    let c_pass = opt_cstr(creds.map(|(_, p)| p));

    let result = unsafe {
        oci_push(
            c_ref.as_ptr(),
            c_src.as_ptr(),
            c_platform.as_ptr(),
            c_user.as_ptr(),
            c_pass.as_ptr(),
        )
    };
    unsafe { consume(result) }
}

/// Resolve a reference to its digest without downloading content.
pub fn resolve(reference: &str, creds: Option<(&str, &str)>) -> Result<OciOutcome> {
    let c_ref = cstr(reference);
    let c_user = opt_cstr(creds.map(|(u, _)| u));
    let c_pass = opt_cstr(creds.map(|(_, p)| p));

    let result = unsafe { oci_resolve(c_ref.as_ptr(), c_user.as_ptr(), c_pass.as_ptr()) };
    unsafe { consume(result) }
}

/// List tags available for a repository.
pub fn list_tags(reference: &str, creds: Option<(&str, &str)>) -> Result<Vec<String>> {
    let c_ref = cstr(reference);
    let c_user = opt_cstr(creds.map(|(u, _)| u));
    let c_pass = opt_cstr(creds.map(|(_, p)| p));

    let r = unsafe { oci_list_tags(c_ref.as_ptr(), c_user.as_ptr(), c_pass.as_ptr()) };

    if r.ok == 0 {
        let msg = unsafe {
            if r.error.is_null() {
                "unknown error".to_owned()
            } else {
                CStr::from_ptr(r.error).to_string_lossy().into_owned()
            }
        };
        unsafe { oci_free(r) };
        return Err(anyhow::anyhow!("{msg}"));
    }

    // Decode the double-NUL-terminated tag list.
    let tags = if r.tags.is_null() {
        vec![]
    } else {
        unsafe { decode_tag_list(r.tags) }
    };

    unsafe { oci_free(r) };
    Ok(tags)
}

/// Decode a double-NUL-terminated list of NUL-separated C strings.
///
/// # Safety
/// `ptr` must point to a buffer of the form `"tag1\0tag2\0\0"`.
unsafe fn decode_tag_list(ptr: *const c_char) -> Vec<String> {
    let mut tags = Vec::new();
    let mut p = ptr;
    loop {
        let s = CStr::from_ptr(p);
        let bytes = s.to_bytes();
        if bytes.is_empty() {
            break; // double-NUL terminator
        }
        tags.push(String::from_utf8_lossy(bytes).into_owned());
        // Advance past this string's NUL terminator.
        p = p.add(bytes.len() + 1);
    }
    tags
}

// ---------------------------------------------------------------------------
// Compatibility type alias used by commands that still reference OciTransport
// ---------------------------------------------------------------------------

/// Zero-size handle — the FFI functions are free functions now, so no handle
/// state is required.  This type exists to minimise churn in call sites.
pub struct OciTransport;

impl OciTransport {
    /// No-op constructor — kept for call-site compatibility.
    pub fn new() -> Self {
        OciTransport
    }

    pub fn pull(
        &self,
        reference: &str,
        dest_dir: &Path,
        platform: Option<&str>,
        creds: Option<(&str, &str)>,
    ) -> Result<OciOutcome> {
        pull(reference, dest_dir, platform, creds)
    }

    pub fn push(
        &self,
        reference: &str,
        src_dir: &Path,
        platform: Option<&str>,
        creds: Option<(&str, &str)>,
    ) -> Result<OciOutcome> {
        push(reference, src_dir, platform, creds)
    }

    pub fn resolve(&self, reference: &str, creds: Option<(&str, &str)>) -> Result<OciOutcome> {
        resolve(reference, creds)
    }

    pub fn list_tags(&self, reference: &str, creds: Option<(&str, &str)>) -> Result<Vec<String>> {
        list_tags(reference, creds)
    }
}
