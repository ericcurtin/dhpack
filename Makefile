.PHONY: all build release oci-transport test clean install fmt lint

# Default target
all: oci-transport build

BUILD_DIR := build

# Detect platform for shared library extension.
UNAME_S := $(shell uname -s)
ifeq ($(UNAME_S),Darwin)
  LIB_EXT  := dylib
  LIB_NAME := liboci_transport.dylib
else ifeq ($(UNAME_S),Linux)
  LIB_EXT  := so
  LIB_NAME := liboci_transport.so
else
  LIB_EXT  := dll
  LIB_NAME := oci_transport.dll
endif

# ─── Go OCI transport shared library ────────────────────────────────────────

oci-transport:
	@echo "==> Building liboci_transport (Go, c-shared)"
	mkdir -p $(BUILD_DIR)
	cd oci-transport && go build -buildmode=c-shared \
	  -o ../$(BUILD_DIR)/$(LIB_NAME) ./lib/
	@echo "--> $(BUILD_DIR)/$(LIB_NAME)"

# Cross-compile for all supported platforms.
oci-transport-all-platforms:
	@echo "==> Cross-compiling liboci_transport for all platforms"
	mkdir -p $(BUILD_DIR)
	cd oci-transport && \
	  GOOS=linux   GOARCH=amd64 CGO_ENABLED=1 go build -buildmode=c-shared -o ../$(BUILD_DIR)/liboci_transport-linux-amd64.so   ./lib/ && \
	  GOOS=linux   GOARCH=arm64 CGO_ENABLED=1 go build -buildmode=c-shared -o ../$(BUILD_DIR)/liboci_transport-linux-arm64.so   ./lib/ && \
	  GOOS=darwin  GOARCH=amd64 CGO_ENABLED=1 go build -buildmode=c-shared -o ../$(BUILD_DIR)/liboci_transport-darwin-amd64.dylib ./lib/ && \
	  GOOS=darwin  GOARCH=arm64 CGO_ENABLED=1 go build -buildmode=c-shared -o ../$(BUILD_DIR)/liboci_transport-darwin-arm64.dylib ./lib/ && \
	  GOOS=windows GOARCH=amd64 CGO_ENABLED=1 go build -buildmode=c-shared -o ../$(BUILD_DIR)/oci_transport-windows-amd64.dll   ./lib/ && \
	  GOOS=windows GOARCH=arm64 CGO_ENABLED=1 go build -buildmode=c-shared -o ../$(BUILD_DIR)/oci_transport-windows-arm64.dll   ./lib/

# ─── Rust dhpack ────────────────────────────────────────────────────────────
#
# The build.rs script compiles the shared library itself, but during
# development we pre-build it here so the library is available in BUILD_DIR
# for manual testing outside of Cargo.

build: oci-transport
	@echo "==> Building dhpack (Rust, dev)"
	cargo build
	mkdir -p $(BUILD_DIR)
	cp target/debug/dhpack $(BUILD_DIR)/dhpack
	@echo "--> $(BUILD_DIR)/dhpack"

release: oci-transport
	@echo "==> Building dhpack (Rust, release)"
	cargo build --release
	mkdir -p $(BUILD_DIR)
	cp target/release/dhpack $(BUILD_DIR)/dhpack
	@echo "--> $(BUILD_DIR)/dhpack"

# Build both in release mode.
dist: release
	@echo "==> dist artifacts in $(BUILD_DIR)/"
	ls -lh $(BUILD_DIR)/

# ─── Testing ────────────────────────────────────────────────────────────────

test:
	@echo "==> Running Rust tests"
	cargo test
	@echo "==> Running Go tests"
	cd oci-transport && go test ./...

# ─── Code quality ───────────────────────────────────────────────────────────

fmt:
	cargo fmt
	cd oci-transport && gofmt -w .

lint:
	cargo clippy -- -D warnings
	cd oci-transport && go vet ./...

# ─── Install ─────────────────────────────────────────────────────────────────

install: dist
	install -d ~/.local/bin
	install -d ~/.local/lib
	install -m 755 $(BUILD_DIR)/dhpack ~/.local/bin/dhpack
	install -m 755 $(BUILD_DIR)/$(LIB_NAME) ~/.local/lib/$(LIB_NAME)
	@echo "Installed dhpack to ~/.local/bin/"
	@echo "Installed $(LIB_NAME) to ~/.local/lib/"
	@echo "Ensure ~/.local/lib is in your dynamic linker path:"
	@echo "  export DYLD_LIBRARY_PATH=~/.local/lib  # macOS"
	@echo "  export LD_LIBRARY_PATH=~/.local/lib    # Linux"

# ─── Cleanup ─────────────────────────────────────────────────────────────────

clean:
	cargo clean
	rm -rf $(BUILD_DIR)
	cd oci-transport && go clean -cache

$(BUILD_DIR):
	mkdir -p $(BUILD_DIR)
