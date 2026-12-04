#!/bin/sh
# Baut das Browser-Deployment (web/index.html + web/mq_js_bundle.js + web/galactic-4x.wasm).
set -eu

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

# Rust-Toolchain + WASM-Target sicherstellen
rustup target add wasm32-unknown-unknown >/dev/null 2>&1 || true

echo ">> cargo build --target wasm32-unknown-unknown --release"
cargo build --target wasm32-unknown-unknown --release

mkdir -p web
cp target/wasm32-unknown-unknown/release/galactic-4x.wasm web/galactic-4x.wasm

if [ ! -f web/mq_js_bundle.js ]; then
    echo ">> lade macroquad Web-Glue (mq_js_bundle.js)"
    curl -sL -o web/mq_js_bundle.js \
        "https://not-fl3.github.io/miniquad-samples/mq_js_bundle.js"
fi

echo ">> fertig: web/ ist bereit zum Ausliefern (z. B. python3 -m http.server -d web 8080)"
