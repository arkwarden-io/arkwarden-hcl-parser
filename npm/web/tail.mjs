// The Rust crate's MAX_SOURCE_BYTES: known before the module is loaded.
export const MAX_SOURCE_BYTES = 1024 * 1024;

const api = wrap(glue, MAX_SOURCE_BYTES);
let ready = false;

/**
 * Loads the WebAssembly module. See web.d.mts.
 */
export async function init(source = new URL("./arkwarden_hcl_parser_bg.wasm", import.meta.url)) {
  await load({ module_or_path: source });
  ready = true;
}

function loaded() {
  if (!ready) throw new Error("the HCL parser is not loaded: call `await init()` first");
  return api;
}

export function parse(source) {
  return loaded().parse(source);
}

export function parseExpression(source) {
  return loaded().parseExpression(source);
}
