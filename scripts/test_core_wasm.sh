#!/usr/bin/env bash
# Run the in-memory API in a bare WebAssembly instance (no WASI or JS imports).
set -euo pipefail
cd "$(dirname "$0")/.."
target=wasm32-unknown-unknown
out=${CARGO_TARGET_DIR:-target}/$target/release
cargo build --locked -p vibe-emu-core --lib --no-default-features --target "$target" --release

# Match the 16 MiB stack of the native checkpoint decoder.
rustc --edition 2024 --target "$target" -O -C link-arg=-zstack-size=16777216 \
    --extern "vibe_emu_core=$out/libvibe_emu_core.rlib" \
    -o "$out/test_core.wasm" scripts/test_core_wasm.rs
node - "$out/test_core.wasm" <<'JS'
const bytes = require("node:fs").readFileSync(process.argv[2]);
const instance = new WebAssembly.Instance(new WebAssembly.Module(bytes), {});
process.exitCode = instance.exports.main(0, 0);
JS
