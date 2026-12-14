#!/bin/sh
# Emit the freestanding kernel as a relocatable object. Only the seed
# consumes it. ao build itself uses no toolchain, shell, or build tree.
set -eu
export LC_ALL=C CARGO_NET_OFFLINE=true SOURCE_DATE_EPOCH=0
ulimit -c 0
cd "$(dirname "$0")/.."
root=$(pwd -P)
export CARGO_TARGET_DIR=$root/_build/cargo
mkdir -p _build/bin
export AO_NATIVE=$root/_build/kernel.o
export RUSTFLAGS="--remap-path-prefix=$root=/ao -C debuginfo=0 -C link-arg=-Wl,--build-id=none"
rustc --edition=2021 --crate-type=lib --emit=obj -C opt-level=2 -C panic=abort \
  -C relocation-model=static -C codegen-units=1 --remap-path-prefix="$root=/ao" \
  bootstrap/src/native.rs -o "$AO_NATIVE"
cargo build --manifest-path bootstrap/Cargo.toml --bin ao --offline --frozen --release
cp "$CARGO_TARGET_DIR/release/ao" _build/bin/ao
