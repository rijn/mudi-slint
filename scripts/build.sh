#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
target=aarch64-unknown-linux-musl
host=$(rustc -vV | sed -n 's/^host: //p')
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER="${CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER:-$(rustc --print sysroot)/lib/rustlib/$host/bin/rust-lld}"
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_RUSTFLAGS="${CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_RUSTFLAGS:--C linker-flavor=ld.lld -C link-self-contained=yes}"
CARGO_ENCODED_RUSTFLAGS=$(python3 scripts/build_paths.py)
export CARGO_ENCODED_RUSTFLAGS
cargo build --locked --release --target "$target"
python3 -B scripts/package.py "${CARGO_TARGET_DIR:-target}/$target/release/mudi-slint"
