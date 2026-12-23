#!/bin/sh
# Builds Mnemo's own code (crates/mnemo-web) for the browser, into web/src/engine/.
# Needs: rustup target add wasm32-unknown-unknown
#        cargo install wasm-bindgen-cli --version <the wasm-bindgen version in Cargo.lock>
set -e
cd "$(dirname "$0")/../.."
target="${CARGO_TARGET_DIR:-target}"
cargo build -p mnemo-web --profile web --target wasm32-unknown-unknown
wasm-bindgen --target web --out-dir web/src/engine --out-name mnemo \
  "$target/wasm32-unknown-unknown/web/mnemo_web.wasm"
if [ -x web/node_modules/.bin/wasm-opt ]; then
  web/node_modules/.bin/wasm-opt -O2 --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext --enable-mutable-globals --enable-reference-types --enable-multivalue --enable-simd -o web/src/engine/mnemo_bg.wasm web/src/engine/mnemo_bg.wasm
fi
ls -l web/src/engine/mnemo_bg.wasm
