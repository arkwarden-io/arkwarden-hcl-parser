// SPDX-License-Identifier: Apache-2.0
"use strict";

// The entry point for Node.js. The WebAssembly module and its glue are built by
// scripts/build-npm.sh; wrap.js checks what the glue is given.
const wasm = require("./dist/arkwarden_hcl_parser.js");
const wrap = require("./wrap.js");

// The largest source `parse` reads, in bytes: the same limit as the Rust crate's.
const MAX_SOURCE_BYTES = wasm.max_source_bytes();

const { parse, parseExpression } = wrap(wasm, MAX_SOURCE_BYTES);

module.exports = { parse, parseExpression, MAX_SOURCE_BYTES };
