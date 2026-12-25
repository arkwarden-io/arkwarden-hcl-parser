// SPDX-License-Identifier: Apache-2.0

/** A position in the source. */
export interface Position {
  /** 1-based line. */
  line: number;
  /** 1-based column, in UTF-16 code units. */
  column: number;
  /** Offset from the start of the source, in UTF-16 code units: `source.slice(start.offset, end.offset)`. */
  offset: number;
  /** Offset from the start of the source, in UTF-8 bytes. */
  byte: number;
}

/** A range of the source, `start` inclusive and `end` exclusive. */
export interface Range {
  start: Position;
  end: Position;
}

/** An attribute, `name = expression`. */
export interface Attribute {
  name: string;
  /** The expression's source text, exactly as written. Nothing is evaluated. */
  expression: string;
  /** From the name to the end of the expression. */
  range: Range;
  name_range: Range;
  expression_range: Range;
}

/** A block, `type "label" ... { body }`. */
export interface Block {
  /** The block type, such as `resource`, `module` or `lifecycle`. */
  type: string;
  /** The labels, unquoted. */
  labels: string[];
  /** From the type to the closing brace. */
  range: Range;
  type_range: Range;
  /** Each label as written, quotes included. */
  label_ranges: Range[];
  attributes: Attribute[];
  blocks: Block[];
}

/** One parsed file: its top-level attributes and blocks, in source order. */
export interface Document {
  attributes: Attribute[];
  blocks: Block[];
}

/** Thrown by `parse` when the source is not valid HCL. */
export interface HclParseError extends Error {
  /** 1-based line of the error. */
  line: number;
  /** 1-based column of the error, in UTF-16 code units, as in `Position`. */
  column: number;
  /** The parser's message without the location. */
  reason: string;
}

/**
 * The largest source `parse` reads, in bytes: 1 MiB. A larger one is an error, so that a
 * hostile or generated file cannot use all the memory of the process.
 */
export const MAX_SOURCE_BYTES: number;

/**
 * Parses one HCL file in the native syntax (`.tf`, `.tofu`; not `.tf.json`).
 *
 * Throws an `HclParseError` when the source is not valid HCL, or is over `MAX_SOURCE_BYTES`, a
 * `TypeError` when `source` is not a string (decode a Buffer first), and an `Error` when the
 * WebAssembly module runs out of memory. It is synchronous: a source of nothing but empty blocks
 * takes a couple of seconds per megabyte and the result holds up to about 600 times its size in memory, so
 * parse untrusted sources in a worker.
 */
export function parse(source: string): Document;

/** What a node of an expression is, by `type`. */
export type ExpressionKind =
  | { type: "null" }
  | { type: "bool"; value: boolean }
  | { type: "number"; value: number }
  /** A quoted string without `${` or `%{`, or an object key written as a bare name. */
  | { type: "string"; value: string }
  /** A quoted string with interpolations or directives, or a heredoc. */
  | { type: "template"; heredoc: boolean; parts: TemplatePart[] }
  | { type: "tuple"; items: Expression[] }
  /** The items as written: Terraform takes the last of a repeated key. */
  | { type: "object"; items: ObjectItem[] }
  | { type: "variable"; name: string }
  | { type: "traversal"; root: Expression; steps: TraversalStep[] }
  | { type: "call"; name: string; args: Expression[]; expand_final: boolean }
  | { type: "parentheses"; expression: Expression }
  | { type: "conditional"; condition: Expression; true_result: Expression; false_result: Expression }
  | { type: "unary"; operator: "-" | "!"; operand: Expression }
  | { type: "binary"; operator: string; left: Expression; right: Expression }
  /** `[for ...]`, or with a `key`, `{for ... : key => value}`. */
  | {
      type: "for";
      key_var: string | null;
      value_var: string;
      collection: Expression;
      key: Expression | null;
      value: Expression;
      grouping: boolean;
      condition: Expression | null;
    };

/** One node of an expression. `range` counts from the start of the text given to `parseExpression`. */
export type Expression = ExpressionKind & { range: Range };

/** One `key = value` of an object. */
export interface ObjectItem {
  key: Expression;
  value: Expression;
  /** From the start of the key to the end of the value. */
  range: Range;
}

/** One step of a traversal: `.name`, `[key]` (or the legacy `.0`), `.*` or `[*]` (`full`). */
export type TraversalStep =
  | { type: "attr"; name: string; range: Range }
  | { type: "index"; key: Expression; range: Range }
  | { type: "splat"; full: boolean; range: Range };

/**
 * A piece of a template. A literal's `value` has its escapes decoded in a quoted string; in a
 * heredoc it is the text as written, indentation included. `~` markers are not applied.
 */
export type TemplatePart =
  | { type: "literal"; value: string; range: Range }
  | { type: "interpolation"; expression: Expression; range: Range }
  | { type: "if"; condition: Expression; then: TemplatePart[]; else: TemplatePart[]; range: Range }
  | {
      type: "for";
      key_var: string | null;
      value_var: string;
      collection: Expression;
      parts: TemplatePart[];
      range: Range;
    };

/**
 * Parses the text of one expression, as `Attribute.expression` gives it, into a tree. Nothing is
 * evaluated. To place a node in the file, add `attribute.expression_range.start.offset` to its
 * offsets.
 *
 * Throws as `parse` does; a tree more than 128 deep (`a + b + c` is one level for each operator)
 * is an `HclParseError` too. A source at the size limit that is one list of half a million
 * numbers takes about five seconds and 450 MB.
 */
export function parseExpression(source: string): Expression;
