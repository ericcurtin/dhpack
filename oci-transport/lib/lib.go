// Package lib exposes OCI registry operations as C-callable functions so that
// the dhpack Rust binary can link against this code as a shared library
// (liboci_transport.so / .dylib / .dll) rather than spawning a subprocess.
//
// Build with:
//
//	go build -buildmode=c-shared -o liboci_transport.so ./lib/
//
// The exported C API is:
//
//	OciResult oci_pull   (const char *ref, const char *dest, const char *platform,
//	                      const char *username, const char *password);
//	OciResult oci_push   (const char *ref, const char *src,  const char *platform,
//	                      const char *username, const char *password);
//	OciResult oci_resolve(const char *ref, const char *username, const char *password);
//	OciResult oci_list_tags(const char *ref, const char *username, const char *password);
//	void      oci_free   (OciResult r);
//
// OciResult is a C struct:
//
//	typedef struct {
//	    int   ok;        // 1 = success, 0 = failure
//	    char *digest;    // heap-allocated, free with oci_free
//	    long  size;
//	    char *media_type;// heap-allocated, free with oci_free
//	    char *tags;      // NUL-separated tag list, terminated by double-NUL; free with oci_free
//	    char *error;     // heap-allocated error string on failure, NULL on success; free with oci_free
//	} OciResult;
package main

// #include <stdlib.h>
// #include <string.h>
//
// typedef struct {
//     int   ok;
//     char *digest;
//     long  size;
//     char *media_type;
//     char *tags;
//     char *error;
// } OciResult;
import "C"

import (
	"archive/tar"
	"compress/bzip2"
	"compress/gzip"
	"context"
	"encoding/json"
	"fmt"
	"io"
	"os"
	"path/filepath"
	"strings"
	"unsafe"

	"github.com/containerd/containerd/v2/core/images"
	"github.com/containerd/containerd/v2/core/remotes"
	"github.com/containerd/containerd/v2/core/remotes/docker"
	"github.com/distribution/reference"
	ocispec "github.com/opencontainers/image-spec/specs-go/v1"
	"github.com/klauspost/compress/zstd"
)

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

func goStr(s *C.char) string {
	if s == nil {
		return ""
	}
	return C.GoString(s)
}

func okResult(digest string, size int64, mediaType string) C.OciResult {
	return C.OciResult{
		ok:         1,
		digest:     C.CString(digest),
		size:       C.long(size),
		media_type: C.CString(mediaType),
		tags:       nil,
		error:      nil,
	}
}

func errResult(msg string) C.OciResult {
	return C.OciResult{
		ok:    0,
		error: C.CString(msg),
	}
}

func newResolver(username, password string) remotes.Resolver {
	var creds func(string) (string, string, error)
	if username != "" || password != "" {
		u, p := username, password
		creds = func(string) (string, string, error) { return u, p, nil }
	}
	return docker.NewResolver(docker.ResolverOptions{
		Hosts: docker.ConfigureDefaultRegistries(
			docker.WithAuthorizer(
				docker.NewDockerAuthorizer(docker.WithAuthCreds(creds)),
			),
		),
	})
}

// ---------------------------------------------------------------------------
// Exported: oci_pull
// ---------------------------------------------------------------------------

//export oci_pull
func oci_pull(cRef, cDest, cPlatform, cUsername, cPassword *C.char) C.OciResult {
	ref := goStr(cRef)
	dest := goStr(cDest)
	platform := goStr(cPlatform)
	username := goStr(cUsername)
	password := goStr(cPassword)

	if ref == "" {
		return errResult("ref is required")
	}
	if dest == "" {
		return errResult("dest is required")
	}

	ctx := context.Background()
	resolver := newResolver(username, password)

	name, desc, err := resolver.Resolve(ctx, ref)
	if err != nil {
		return errResult(fmt.Sprintf("resolve %s: %v", ref, err))
	}

	fetcher, err := resolver.Fetcher(ctx, name)
	if err != nil {
		return errResult(fmt.Sprintf("fetcher: %v", err))
	}

	if err := os.MkdirAll(dest, 0o755); err != nil {
		return errResult(fmt.Sprintf("mkdir %s: %v", dest, err))
	}

	targetDesc, err := selectPlatform(ctx, fetcher, desc, platform)
	if err != nil {
		return errResult(fmt.Sprintf("select platform: %v", err))
	}

	if err := pullManifest(ctx, fetcher, targetDesc, dest); err != nil {
		return errResult(fmt.Sprintf("pull: %v", err))
	}

	return okResult(targetDesc.Digest.String(), targetDesc.Size, targetDesc.MediaType)
}

// ---------------------------------------------------------------------------
// Exported: oci_push
// ---------------------------------------------------------------------------

//export oci_push
func oci_push(cRef, cSrc, cPlatform, cUsername, cPassword *C.char) C.OciResult {
	return errResult("push is not yet implemented")
}

// ---------------------------------------------------------------------------
// Exported: oci_resolve
// ---------------------------------------------------------------------------

//export oci_resolve
func oci_resolve(cRef, cUsername, cPassword *C.char) C.OciResult {
	ref := goStr(cRef)
	if ref == "" {
		return errResult("ref is required")
	}

	ctx := context.Background()
	_, desc, err := newResolver(goStr(cUsername), goStr(cPassword)).Resolve(ctx, ref)
	if err != nil {
		return errResult(fmt.Sprintf("resolve: %v", err))
	}

	return okResult(desc.Digest.String(), desc.Size, desc.MediaType)
}

// ---------------------------------------------------------------------------
// Exported: oci_list_tags
//
// Tags are returned in the `tags` field as a sequence of NUL-terminated
// strings with a final empty string (double-NUL terminator), matching the
// common C convention for string arrays.
// ---------------------------------------------------------------------------

//export oci_list_tags
func oci_list_tags(cRef, cUsername, cPassword *C.char) C.OciResult {
	ref := goStr(cRef)
	if ref == "" {
		return errResult("ref is required")
	}

	named, err := reference.ParseNormalizedNamed(ref)
	if err != nil {
		return errResult(fmt.Sprintf("parse ref: %v", err))
	}
	named = reference.TagNameOnly(named)

	ctx := context.Background()
	resolver := newResolver(goStr(cUsername), goStr(cPassword))
	fetcher, err := resolver.Fetcher(ctx, named.String())
	if err != nil {
		return errResult(fmt.Sprintf("fetcher: %v", err))
	}

	type tagger interface{ Tags(context.Context) ([]string, error) }
	t, ok := fetcher.(tagger)
	if !ok {
		return errResult("tag listing not supported by resolver")
	}

	tags, err := t.Tags(ctx)
	if err != nil {
		return errResult(fmt.Sprintf("list tags: %v", err))
	}

	// Pack tags into a double-NUL-terminated byte buffer.
	var buf []byte
	for _, tag := range tags {
		buf = append(buf, []byte(tag)...)
		buf = append(buf, 0)
	}
	buf = append(buf, 0) // final terminator

	r := C.OciResult{ok: 1}
	r.tags = (*C.char)(C.CBytes(buf))
	return r
}

// ---------------------------------------------------------------------------
// Exported: oci_free
//
// Rust calls this to release the heap memory allocated by Go for string
// fields in OciResult.  Go allocated them with C.CString / C.CBytes, which
// both use C.malloc, so C.free is the correct deallocator.
// ---------------------------------------------------------------------------

//export oci_free
func oci_free(r C.OciResult) {
	if r.digest != nil {
		C.free(unsafe.Pointer(r.digest))
	}
	if r.media_type != nil {
		C.free(unsafe.Pointer(r.media_type))
	}
	if r.tags != nil {
		C.free(unsafe.Pointer(r.tags))
	}
	if r.error != nil {
		C.free(unsafe.Pointer(r.error))
	}
}

// ---------------------------------------------------------------------------
// Platform selection
// ---------------------------------------------------------------------------

func selectPlatform(ctx context.Context, fetcher remotes.Fetcher, desc ocispec.Descriptor, want string) (ocispec.Descriptor, error) {
	if !images.IsIndexType(desc.MediaType) {
		return desc, nil
	}
	rc, err := fetcher.Fetch(ctx, desc)
	if err != nil {
		return desc, fmt.Errorf("fetch index: %w", err)
	}
	defer rc.Close()

	var idx ocispec.Index
	if err := json.NewDecoder(rc).Decode(&idx); err != nil {
		return desc, fmt.Errorf("decode index: %w", err)
	}
	if len(idx.Manifests) == 0 {
		return desc, fmt.Errorf("empty index")
	}
	if want == "" {
		return idx.Manifests[0], nil
	}
	for _, m := range idx.Manifests {
		if m.Platform == nil {
			continue
		}
		p := m.Platform.OS + "/" + m.Platform.Architecture
		if p == want || p+"/"+m.Platform.Variant == want {
			return m, nil
		}
	}
	return desc, fmt.Errorf("no manifest for platform %q", want)
}

// ---------------------------------------------------------------------------
// Manifest traversal and layer extraction
// ---------------------------------------------------------------------------

func pullManifest(ctx context.Context, fetcher remotes.Fetcher, desc ocispec.Descriptor, destDir string) error {
	rc, err := fetcher.Fetch(ctx, desc)
	if err != nil {
		return fmt.Errorf("fetch manifest: %w", err)
	}
	defer rc.Close()

	var manifest ocispec.Manifest
	if err := json.NewDecoder(rc).Decode(&manifest); err != nil {
		return fmt.Errorf("decode manifest: %w", err)
	}

	for i, layer := range manifest.Layers {
		if err := extractLayer(ctx, fetcher, layer, destDir); err != nil {
			return fmt.Errorf("layer[%d] %s: %w", i, layer.Digest, err)
		}
	}
	return nil
}

func extractLayer(ctx context.Context, fetcher remotes.Fetcher, desc ocispec.Descriptor, destDir string) error {
	rc, err := fetcher.Fetch(ctx, desc)
	if err != nil {
		return fmt.Errorf("fetch layer: %w", err)
	}
	defer rc.Close()

	var r io.Reader = rc
	mt := desc.MediaType

	switch {
	case mt == ocispec.MediaTypeImageLayerGzip ||
		mt == "application/vnd.docker.image.rootfs.diff.tar.gzip" ||
		strings.HasSuffix(mt, "+gzip"):
		gz, err := gzip.NewReader(rc)
		if err != nil {
			return fmt.Errorf("gzip reader: %w", err)
		}
		defer gz.Close()
		r = gz

	case mt == ocispec.MediaTypeImageLayerZstd ||
		strings.HasSuffix(mt, "+zstd"):
		zr, err := zstd.NewReader(rc)
		if err != nil {
			return fmt.Errorf("zstd reader: %w", err)
		}
		defer zr.Close()
		r = zr

	case strings.HasSuffix(mt, "+bzip2"):
		r = bzip2.NewReader(rc)
	}

	return extractTar(r, destDir)
}

func extractTar(r io.Reader, destDir string) error {
	tr := tar.NewReader(r)
	for {
		hdr, err := tr.Next()
		if err == io.EOF {
			break
		}
		if err != nil {
			return fmt.Errorf("tar next: %w", err)
		}

		name := filepath.Clean(strings.TrimPrefix(hdr.Name, "/"))
		if strings.HasPrefix(name, "..") {
			continue
		}

		target := filepath.Join(destDir, name)

		switch hdr.Typeflag {
		case tar.TypeDir:
			if err := os.MkdirAll(target, os.FileMode(hdr.Mode)|0o100); err != nil {
				return err
			}

		case tar.TypeReg:
			if err := os.MkdirAll(filepath.Dir(target), 0o755); err != nil {
				return err
			}
			f, err := os.OpenFile(target, os.O_CREATE|os.O_WRONLY|os.O_TRUNC, os.FileMode(hdr.Mode))
			if err != nil {
				return err
			}
			if _, err := io.Copy(f, tr); err != nil {
				f.Close()
				return err
			}
			f.Close()

		case tar.TypeSymlink:
			if err := os.MkdirAll(filepath.Dir(target), 0o755); err != nil {
				return err
			}
			_ = os.Remove(target)
			if err := os.Symlink(hdr.Linkname, target); err != nil {
				return err
			}

		case tar.TypeLink:
			linkTarget := filepath.Join(destDir, filepath.Clean(hdr.Linkname))
			if err := os.MkdirAll(filepath.Dir(target), 0o755); err != nil {
				return err
			}
			_ = os.Remove(target)
			if err := os.Link(linkTarget, target); err != nil {
				if copyErr := copyFile(linkTarget, target); copyErr != nil {
					return fmt.Errorf("link fallback copy: %w", copyErr)
				}
			}
		}
	}
	return nil
}

func copyFile(src, dst string) error {
	in, err := os.Open(src)
	if err != nil {
		return err
	}
	defer in.Close()
	out, err := os.Create(dst)
	if err != nil {
		return err
	}
	defer out.Close()
	_, err = io.Copy(out, in)
	return err
}

// Required by cgo for c-shared build mode.
func main() {}
