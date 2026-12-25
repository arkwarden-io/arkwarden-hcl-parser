// SPDX-License-Identifier: Apache-2.0
// The ES module build, for browsers, workers, bundlers and Node.js ESM: the same data and
// errors as the Node.js entry, after `await init()`.
import type { Document, Expression } from "./index.js";

export type {
  Attribute,
  Block,
  Document,
  Expression,
  HclParseError,
  ObjectItem,
  Position,
  Range,
  TemplatePart,
  TraversalStep,
} from "./index.js";

/** What the WebAssembly module can be loaded from. */
export type InitSource = BufferSource | WebAssembly.Module | Response | URL | string;

/**
 * Loads the WebAssembly module; call it before `parse`. A later call does nothing.
 *
 * Without an argument it fetches the `.wasm` file next to this module, which bundlers that
 * understand `new URL(file, import.meta.url)` copy into their output. Otherwise pass its URL or
 * a `Response` for it, or its bytes (Node.js: `fetch` does not read `file:` URLs, so read
 * `@arkwarden/hcl-parser/parser.wasm` and pass the bytes).
 */
export function init(source?: InitSource | Promise<InitSource>): Promise<void>;

/** The largest source `parse` reads, in bytes: 1 MiB. */
export const MAX_SOURCE_BYTES: number;

/** `parse` of the Node.js entry. Throws an `Error` before `init` has resolved. */
export function parse(source: string): Document;

/** `parseExpression` of the Node.js entry. Throws an `Error` before `init` has resolved. */
export function parseExpression(source: string): Expression;
