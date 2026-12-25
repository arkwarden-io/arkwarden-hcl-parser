// SPDX-License-Identifier: Apache-2.0
// The checks around the WebAssembly glue, shared by both builds: index.js requires this
// file, and scripts/build-npm.sh copies it into the ES module of the web build. The glue
// is only ever called through here, because it traps, with a message that says nothing
// about the cause, on a value that is not a string.

function describe(value) {
  if (value === null) return "null";
  if (Array.isArray(value)) return "an array";
  if (typeof value === "string") return "a string";
  if (value instanceof String) return "a String object";
  if (typeof value === "object") {
    if (typeof Buffer !== "undefined" && Buffer.isBuffer(value)) {
      return "a Buffer (decode it first, with buffer.toString('utf8') or fs.readFileSync(path, 'utf8'))";
    }
    const name = Object.getPrototypeOf(value)?.constructor?.name;
    if (ArrayBuffer.isView(value) || value instanceof ArrayBuffer) {
      return `${name} (decode it first, with new TextDecoder().decode(bytes))`;
    }
    return name && name !== "Object" ? `an object (${name})` : "an object";
  }
  return typeof value === "undefined" ? "undefined" : `a ${typeof value}`;
}

// An error shaped like the ones the module throws for invalid HCL.
function located(reason) {
  const error = new Error(`1:1: ${reason}`);
  error.line = 1;
  error.column = 1;
  error.reason = reason;
  return error;
}

// `wasm` is the glue, `maxSourceBytes` the Rust crate's MAX_SOURCE_BYTES.
function wrap(wasm, maxSourceBytes) {
  // Calls one of the glue's parsers on a source that has been checked.
  function call(name, source) {
    if (typeof source !== "string") {
      throw new TypeError(`${name} expects the source as a string, not ${describe(source)}`);
    }
    // A string of N UTF-16 units is at least N bytes in UTF-8, so this much is over the
    // limit whatever it holds, and it is refused before it is copied into the module.
    if (source.length > maxSourceBytes) {
      throw located(
        `the source is ${source.length} UTF-16 code units, over the limit of ${maxSourceBytes} bytes`,
      );
    }
    try {
      return wasm[name === "parse" ? "parse" : "parse_expression"](source);
    } catch (error) {
      // The module traps when it cannot get memory, and on a bug in it; either way
      // the cause is not in the message.
      if (error instanceof WebAssembly.RuntimeError) {
        throw new Error(
          "the HCL parser ran out of memory or failed inside WebAssembly: parse a smaller " +
            `source (at most ${maxSourceBytes} bytes) or run it where more memory is available`,
          { cause: error },
        );
      }
      throw error;
    }
  }

  /** See index.d.ts. */
  const parse = (source) => call("parse", source);
  const parseExpression = (source) => call("parseExpression", source);

  return { parse, parseExpression };
}

module.exports = wrap;
