#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
target=aarch64-unknown-linux-musl
host=$(rustc -vV | sed -n 's/^host: //p')
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER="${CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER:-$(rustc --print sysroot)/lib/rustlib/$host/bin/rust-lld}"
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_RUSTFLAGS="${CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_RUSTFLAGS:--C linker-flavor=ld.lld -C link-self-contained=yes}"
cargo build --locked --release --target "$target"
python3 scripts/package.py "${CARGO_TARGET_DIR:-target}/$target/release/mudi-slint"
