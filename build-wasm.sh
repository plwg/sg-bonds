#!/usr/bin/env bash
# Build the Rust core for the browser into web/src/wasm.
set -euo pipefail
cd "$(dirname "$0")"
cargo build --release -p sgbonds-wasm --target wasm32-unknown-unknown
wasm-bindgen --target web --out-dir web/src/wasm --out-name sgbonds \
	target/wasm32-unknown-unknown/release/sgbonds_wasm.wasm
