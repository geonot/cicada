#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
cargo build -p cicada-ffi --release
cargo build -p cicada-ffi --features cli --bin uniffi-bindgen
case "$(uname -s)" in
  Darwin) lib=target/release/libcicada_ffi.dylib ;;
  *) lib=target/release/libcicada_ffi.so ;;
esac
for l in python kotlin swift ruby; do
  ./target/debug/uniffi-bindgen generate --library "$lib" --language "$l" --out-dir "bindings/$l"
done
cargo build -p cicada-wasm --target wasm32-unknown-unknown --release
wasm-bindgen --target web --out-dir bindings/wasm target/wasm32-unknown-unknown/release/cicada_wasm.wasm
