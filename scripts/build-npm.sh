#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
# Builds the WASM module into npm/dist, with its glue for Node.js and, as an ES module,
# for browsers and bundlers (@arkwarden/hcl-parser/web).
# Needs the wasm32-unknown-unknown target and wasm-bindgen-cli at the version
# Cargo.toml pins for the wasm-bindgen crate.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --release --locked --target wasm32-unknown-unknown
rm -rf npm/dist
bindgen() {
  wasm-bindgen --no-typescript --remove-name-section --remove-producers-section --out-name arkwarden_hcl_parser "$@" \
    target/wasm32-unknown-unknown/release/arkwarden_hcl_parser.wasm
}
bindgen --target nodejs --out-dir npm/dist
web=$(mktemp -d)
trap 'rm -rf "$web"' EXIT
bindgen --target web --out-dir "$web"
# Both builds load the one module in npm/dist.
cmp npm/dist/arkwarden_hcl_parser_bg.wasm "$web/arkwarden_hcl_parser_bg.wasm"
cp "$web/arkwarden_hcl_parser.js" npm/dist/web-glue.mjs
{ cat npm/web/head.mjs; sed '/^module\.exports = wrap;$/d' npm/wrap.js; echo; cat npm/web/tail.mjs; } > npm/dist/web.mjs
# npm only packs a LICENSE that sits in the package root.
cp LICENSE npm/LICENSE
