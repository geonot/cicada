#!/bin/sh
set -eu
cd "$(dirname "$0")/../.."
cargo build -p cicada-wasm --target wasm32-unknown-unknown --release
wasm-bindgen --target web --out-dir packages/wasm/pkg target/wasm32-unknown-unknown/release/cicada_wasm.wasm
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
node -e '
const fs = require("fs"), p = "packages/wasm/package.json";
const j = JSON.parse(fs.readFileSync(p, "utf8"));
j.version = process.argv[1];
fs.writeFileSync(p, JSON.stringify(j, null, 2) + "\n");
' "$version"
