#!/bin/sh
# Build the wasm module, copy it next to the frontend, build the server,
# and start both the API (:8008) and the frontend (:4500).
set -e
cd "$(dirname "$0")"
rustup target add wasm32-unknown-unknown 2>/dev/null || true
cargo build --release --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/economy_sim.wasm frontend/
cargo build --release --features server
exec ./target/release/econ-server 127.0.0.1:8008 127.0.0.1:4500 frontend
