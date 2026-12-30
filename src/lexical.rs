// SPDX-License-Identifier: Apache-2.0

//! A light scan of the HCL source for the places where `hcl-edit` and Terraform's
//! parser (`hashicorp/hcl`) read the same text differently.
//!
//! The scan follows the lexical rules of the native syntax: comments, quoted
//! strings, heredocs, template interpolations and directives, brackets and numbers.
//! It does not parse. It does two things, and for [`with_unique_keys`] a third:
//!
//! - It finds text Terraform rejects and `hcl-edit` accepts: a line break inside a
//!   quoted string or label, a carriage return that does not start a line break, a
//!   heredoc whose end marker has no line break after it, a dot with nothing after it
//!   on the line, and `.0.1`, which Terraform reads as a number.
//! - It finds text Terraform accepts and `hcl-edit` reads wrongly, and describes how
//!   to feed `hcl-edit` an equivalent text: a bare carriage return inside a line
//!   comment, which Terraform takes as part of the comment and `hcl-edit` as its end
//!   (turned into a space, same length), a heredoc with nothing in it (given an empty
//!   line, so that `hcl-edit` sees its end marker), a CRLF right after `for`
//!   (turned into a space and a line feed) and an end-marker lookalike inside
//!   a heredoc (given one more character, so that it is not taken for the end).
//! - It finds where every object key starts, so that each can be given a different
//!   prefix: Terraform accepts a key that is repeated, `hcl-edit` does not.
//!
//! It also bounds the work `hcl-edit` can be made to do, before it runs:
//!
//! - `hcl-edit` reads an operand that fails after two or more binary operators twice,
//!   so the work doubles for each construct such an operand is inside of. The scan
//!   weighs each byte by that factor and refuses a text over [`MAX_PARSE_COST`].
//! - `hcl-edit` searches the keys of an object one by one, so the scan refuses more
//!   than [`MAX_OBJECT_KEYS`] object keys in a text, each key counted by the same
//!   factor as the bytes around it.
//! - Comparing two keys that are expressions takes as long as they are long, so the
//!   scan also refuses a text over [`MAX_KEY_COMPARE_COST`].
//!
//! The scan is linear and never panics, whatever the input. Run on text `hcl-edit`
//! has rejected, its answer is only used to say where something is unterminated.

use std::borrow::Cow;

/// How many constructs may be open at once before the scan gives up: `hcl-edit`
/// rejects anything nested that deep, so nothing is lost and the stack stays small.
const MAX_OPEN: usize = 1024;

/// The most object keys in one text, all objects together: `hcl-edit` takes time
/// that grows with the square of the keys of an object. A key counts twice over for
/// every construct around it that `hcl-edit` may read twice.
const MAX_OBJECT_KEYS: usize = 10_000;

/// The most bytes `hcl-edit` may have to compare to tell apart the keys that are
/// neither a name nor a plain string: each such key costs its length for every such
/// key before it in its object, counted by the same factor as the bytes around it.
/// A name or a plain string is compared far faster, so its bytes count for
/// [`NAME_BYTES_PER_COMPARED`] times less.
const MAX_KEY_COMPARE_COST: u64 = 20_000_000;

const NAME_BYTES_PER_COMPARED: u64 = 64;

/// The most a text may cost to parse: its bytes, each counted twice over for every
/// construct around it that `hcl-edit` may read twice.
const MAX_PARSE_COST: u64 = 2 * crate::MAX_SOURCE_BYTES as u64;

/// What the scan found wrong.
#[derive(Debug)]
pub(crate) struct LexError {
    /// Byte offset in the text.
    pub at: usize,
    pub message: String,
}

impl LexError {
    fn new(at: usize, message: impl Into<String>) -> Self {
        Self {
            at,
            message: message.into(),
        }
    }
}

/// One change to the text `hcl-edit` is given. Every change is ASCII.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Edit {
    /// Replaces the byte at the offset with a space.
    Space(usize),
    /// Inserts the byte before the offset.
    Insert(usize, u8),
}

/// The changes to make to a text so that `hcl-edit` reads it as Terraform does.
#[derive(Debug, Default)]
pub(crate) struct Rewrite {
    edits: Vec<Edit>,
    /// Offsets in the rewritten text of the inserted bytes, in order.
    inserted: Vec<usize>,
}

impl Rewrite {
    /// The text `hcl-edit` should read. It is `text` itself when nothing changes.
    pub fn apply<'a>(&mut self, text: &'a str) -> Cow<'a, str> {
        self.inserted.clear();
        if self.edits.is_empty() {
            return Cow::Borrowed(text);
        }
        let bytes = text.as_bytes();
        let mut out = Vec::with_capacity(bytes.len() + self.edits.len());
        let mut from = 0;
        for edit in &self.edits {
            match *edit {
                Edit::Space(at) => {
                    out.extend_from_slice(&bytes[from..at]);
                    out.push(b' ');
                    from = at + 1;
                }
                Edit::Insert(at, byte) => {
                    out.extend_from_slice(&bytes[from..at]);
                    self.inserted.push(out.len());
                    out.push(byte);
                    from = at;
                }
            }
        }
        out.extend_from_slice(&bytes[from..]);
        // Only ASCII was inserted or replaced, at character boundaries.
        match String::from_utf8(out) {
            Ok(rewritten) => Cow::Owned(rewritten),
            Err(_) => {
                self.edits.clear();
                self.inserted.clear();
                Cow::Borrowed(text)
            }
        }
    }

    /// Maps an offset in the rewritten text to the same place in the original.
    pub fn original(&self, offset: usize) -> usize {
        offset - self.inserted.partition_point(|&at| at < offset)
    }

    /// Maps a range in the rewritten text to the original.
    pub fn original_range(&self, range: std::ops::Range<usize>) -> std::ops::Range<usize> {
        self.original(range.start)..self.original(range.end)
    }
}

/// One construct the scan is inside of.
enum Frame<'a> {
    /// `(`, `[` or `{` in code.
    Bracket { open: u8, at: usize, holds: Holds },
    /// `${` or `%{` in a quoted string or heredoc; code until its `}`. `head` is
    /// true in a `%{` until its keyword is read.
    Interpolation { at: usize, head: bool },
    /// A quoted string, after its opening quote, and how many of its `%{ if }` and
    /// `%{ for }` are not yet ended.
    Quoted { at: usize, directives: u32 },
    /// A heredoc, after the line break that ends its first line.
    Heredoc {
        marker: &'a str,
        at: usize,
        /// The next byte starts a line of the heredoc.
        line_start: bool,
        /// The next line is the first one.
        first: bool,
        /// As for [`Frame::Quoted`].
        directives: u32,
    },
}

/// What the parse cost depends on, for the text itself and for each open construct.
#[derive(Clone, Copy, Default)]
struct Level {
    /// The binary operators of the chain being read.
    operators: u32,
    /// How many of the constructs around this one `hcl-edit` may read twice.
    doublings: u32,
    /// In an object, where the key being read starts.
    key_start: Option<usize>,
    /// The `?` of that key still waiting for their `:`.
    conditionals: u32,
    /// The keys of this object so far that are neither a name nor a plain string.
    expression_keys: u64,
    /// The names and plain strings so far.
    name_keys: u64,
}

/// What is between a pair of brackets.
#[derive(Clone, Copy)]
enum Holds {
    /// The body of a block.
    Body,
    /// The items of an object, and whether a key may start here.
    Object(Key),
    /// Anything else.
    Expression,
}

/// Where the scan is in the items of an object.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Key {
    /// The first key, or `for`, comes next.
    First,
    /// A key comes next.
    Next,
    /// Inside a key or a value.
    No,
}

/// What the scan is reading, from the innermost open construct.
#[derive(Clone, Copy)]
enum Mode {
    Code,
    Quoted,
    Heredoc,
}

fn is_digit(byte: Option<u8>) -> bool {
    byte.is_some_and(|b| b.is_ascii_digit())
}

// Identifier characters, as far as the scan cares: any non-ASCII byte counts.
pub(crate) fn is_ident(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-' || byte >= 0x80
}

fn is_blank(byte: u8) -> bool {
    byte == b' ' || byte == b'\t'
}

/// Scans `text`, and returns what to change in it, or what is wrong with it.
pub(crate) fn scan(text: &str) -> Result<Rewrite, LexError> {
    walk(text, false)
}

/// [`scan`], and also puts `_1+`, `_2+` and so on before the object keys, so that no
/// two are equal to `hcl-edit`. The prefixes are not in the original text: the tree
/// gives each an empty range there.
pub(crate) fn with_unique_keys(text: &str) -> Result<Rewrite, LexError> {
    walk(text, true)
}

fn walk(text: &str, unique_keys: bool) -> Result<Rewrite, LexError> {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let at = |i: usize| bytes.get(i).copied();
    let mut rewrite = Rewrite::default();
    let mut frames: Vec<Frame> = Vec::new();
    // A closing bracket that closes nothing: `hcl-edit` reports that one better.
    let mut stray_close = false;
    // In a body, whether the line has had its `=`: a `{` after it is an object.
    let mut assigned = false;
    let mut keys = 0usize;
    // The same keys, each as many times as `hcl-edit` may read it.
    let mut key_cost = 0u64;
    // One more than `frames`: the first is the text itself.
    let mut levels = vec![Level::default()];
    let mut cost = 0u64;
    let mut compare_cost = 0u64;
    let mut i = 0;
    while i < len {
        let start_of_step = i;
        let level = levels.last().copied().unwrap_or_default();
        if frames.len() > MAX_OPEN {
            return Ok(rewrite);
        }
        let mode = match frames.last() {
            Some(Frame::Quoted { .. }) => Mode::Quoted,
            Some(Frame::Heredoc { .. }) => Mode::Heredoc,
            _ => Mode::Code,
        };
        match mode {
            Mode::Quoted => {
                let b = bytes[i];
                match b {
                    b'"' => {
                        // `hcl-edit` would read on past the quote, to the end of
                        // the directive.
                        if open_directives(&frames) > 0 {
                            return Err(LexError::new(i, UNENDED_DIRECTIVE));
                        }
                        frames.pop();
                        i += 1;
                    }
                    // `hcl-edit` takes a backslash in a directive as it is written.
                    b'\\' if open_directives(&frames) > 0 => match escape(&bytes[i..]) {
                        Some((_, length)) => i += length,
                        None => return Err(LexError::new(i, "invalid escape sequence")),
                    },
                    b'\\' => match at(i + 1) {
                        Some(b'\n' | b'\r') | None => i += 1,
                        Some(_) => i += 2,
                    },
                    b'\n' | b'\r' => {
                        return Err(LexError::new(
                            i,
                            "a quoted string cannot contain a line break: end the string \
                             first, or write \\n",
                        ));
                    }
                    b'$' | b'%' => i = template_open(bytes, i, &mut frames),
                    _ => i += 1,
                }
            }
            Mode::Heredoc => {
                i = heredoc_step(text, i, &mut frames, &mut rewrite)?;
            }
            Mode::Code => {
                let b = bytes[i];
                let in_body = matches!(
                    frames.last(),
                    None | Some(Frame::Bracket {
                        holds: Holds::Body,
                        ..
                    })
                );
                if let Some(Frame::Bracket {
                    holds: holds @ Holds::Object(Key::First | Key::Next),
                    ..
                }) = frames.last_mut()
                    && !matches!(b, b' ' | b'\t' | b'\r' | b'\n' | b'#' | b',' | b'}')
                    && !(b == b'/' && matches!(at(i + 1), Some(b'/' | b'*')))
                {
                    if matches!(*holds, Holds::Object(Key::First)) && starts_for(&bytes[i..]) {
                        *holds = Holds::Expression;
                    } else {
                        *holds = Holds::Object(Key::No);
                        keys += 1;
                        key_cost = key_cost.saturating_add(1 << level.doublings.min(32));
                        if keys > MAX_OBJECT_KEYS {
                            return Err(LexError::new(
                                i,
                                format!("more than {MAX_OBJECT_KEYS} object keys"),
                            ));
                        }
                        if key_cost > MAX_OBJECT_KEYS as u64 {
                            return Err(LexError::new(i, TOO_MANY_NESTED_KEYS));
                        }
                        if let Some(level) = levels.last_mut() {
                            level.key_start = Some(i);
                            level.conditionals = 0;
                        }
                        if unique_keys {
                            // The prefix is one more operator before the key.
                            if let Some(level) = levels.last_mut() {
                                level.operators += 1;
                            }
                            let prefix = format!("_{keys}+");
                            let inserts = prefix.bytes().map(|byte| Edit::Insert(i, byte));
                            rewrite.edits.extend(inserts);
                        }
                    }
                }
                if !matches!(b, b' ' | b'\t' | b'\r' | b'\n' | b'#' | b'~')
                    && !(b == b'/' && matches!(at(i + 1), Some(b'/' | b'*')))
                {
                    directive_keyword(&mut frames, &bytes[i..]);
                }
                let newline = b == b'\n' || (b == b'\r' && at(i + 1) == Some(b'\n'));
                if let Some(level) = levels.last_mut()
                    && let Some(start) = level.key_start
                {
                    let ends_key = match b {
                        b'=' => at(i + 1) != Some(b'='),
                        b':' => at(i + 1) != Some(b':') && level.conditionals == 0,
                        _ => newline || b == b',' || b == b'}',
                    };
                    if b == b'?' {
                        level.conditionals += 1;
                    } else if b == b':' && at(i + 1) != Some(b':') && !ends_key {
                        level.conditionals -= 1;
                    }
                    if ends_key {
                        level.key_start = None;
                        let key = text[start..i].trim_end();
                        let (before, per_compared) = if is_name_or_plain_string(key) {
                            (&mut level.name_keys, NAME_BYTES_PER_COMPARED)
                        } else {
                            (&mut level.expression_keys, 1)
                        };
                        let compared = *before * key.len() as u64 / per_compared;
                        *before += 1;
                        compare_cost =
                            compare_cost.saturating_add(compared << level.doublings.min(32));
                        if compare_cost > MAX_KEY_COMPARE_COST {
                            return Err(LexError::new(start, TOO_COSTLY_KEYS));
                        }
                    }
                }
                // A line break ends a chain of operators only where it ends a value.
                let ends_value = matches!(
                    frames.last(),
                    None | Some(Frame::Bracket {
                        holds: Holds::Body | Holds::Object(_),
                        ..
                    })
                );
                if (b == b',' || b == b'?' || (newline && ends_value))
                    && let Some(level) = levels.last_mut()
                {
                    level.operators = 0;
                }
                if newline || b == b',' {
                    if newline && in_body {
                        assigned = false;
                    }
                    // `First` stays: the `for` of an expression may be on a later line.
                    if let Some(Frame::Bracket {
                        holds: holds @ Holds::Object(Key::No | Key::Next),
                        ..
                    }) = frames.last_mut()
                    {
                        *holds = Holds::Object(Key::Next);
                    }
                }
                match b {
                    b'=' => {
                        assigned = true;
                        let comparison = at(i + 1) == Some(b'=');
                        if let Some(level) = levels.last_mut() {
                            level.operators = if comparison { level.operators + 1 } else { 0 };
                        }
                        i += if comparison { 2 } else { 1 };
                    }
                    // `::` is part of a function name; a lone `:` ends a chain.
                    b':' if at(i + 1) == Some(b':') => i += 2,
                    b':' => {
                        if let Some(level) = levels.last_mut() {
                            level.operators = 0;
                        }
                        i += 1;
                    }
                    b' ' | b'\t' | b'\n' => i += 1,
                    b'\r' => {
                        if at(i + 1) == Some(b'\n') {
                            i += 2;
                        } else {
                            return Err(LexError::new(
                                i,
                                "a carriage return must be followed by a line feed",
                            ));
                        }
                    }
                    b'#' => i = line_comment(bytes, i + 1, &mut rewrite),
                    b'/' if at(i + 1) == Some(b'/') => {
                        i = line_comment(bytes, i + 2, &mut rewrite);
                    }
                    b'/' if at(i + 1) == Some(b'*') => match text[i + 2..].find("*/") {
                        Some(end) => i += 2 + end + 2,
                        None => return Err(LexError::new(i, "unterminated comment")),
                    },
                    b'"' => {
                        frames.push(Frame::Quoted {
                            at: i,
                            directives: 0,
                        });
                        i += 1;
                    }
                    b'<' if at(i + 1) == Some(b'<') => {
                        i = heredoc_start(text, i, &mut frames);
                    }
                    b'(' | b'[' | b'{' => {
                        let holds = match b {
                            b'{' if in_body && !assigned => Holds::Body,
                            b'{' => Holds::Object(Key::First),
                            _ => Holds::Expression,
                        };
                        if matches!(holds, Holds::Body) {
                            assigned = false;
                        }
                        frames.push(Frame::Bracket {
                            open: b,
                            at: i,
                            holds,
                        });
                        i += 1;
                    }
                    b')' | b']' | b'}' => {
                        let closes = match frames.last() {
                            Some(Frame::Bracket { open, .. }) => {
                                matches!((*open, b), (b'(', b')') | (b'[', b']') | (b'{', b'}'))
                            }
                            Some(Frame::Interpolation { .. }) => b == b'}',
                            _ => false,
                        };
                        if closes {
                            if matches!(
                                frames.pop(),
                                Some(Frame::Bracket {
                                    holds: Holds::Body,
                                    ..
                                })
                            ) {
                                assigned = false;
                            }
                        } else {
                            stray_close = true;
                        }
                        i += 1;
                    }
                    b'.' => {
                        // A line break after a dot is only an error where line breaks
                        // end the statement: not inside `(`, `[` or a template.
                        let significant = matches!(
                            frames.last(),
                            None | Some(Frame::Bracket { open: b'{', .. })
                        );
                        i = dot(bytes, i, significant)?;
                    }
                    b'0'..=b'9' => i = number(bytes, i)?,
                    // Binary operators, and unary ones, which only add to the count.
                    b'!' | b'<' | b'>' | b'+' | b'-' | b'*' | b'/' | b'%' | b'&' | b'|' => {
                        if let Some(level) = levels.last_mut() {
                            level.operators += 1;
                        }
                        let two = match b {
                            b'!' | b'<' | b'>' => at(i + 1) == Some(b'='),
                            b'&' | b'|' => at(i + 1) == Some(b),
                            _ => false,
                        };
                        i += if two { 2 } else { 1 };
                    }
                    _ if is_ident(b) => {
                        let start = i;
                        while at(i).is_some_and(is_ident) {
                            i += 1;
                        }
                        // `hcl-edit` does not take `for` at the end of a CRLF line as
                        // the start of a `for` expression.
                        if &bytes[start..i] == b"for" && bytes[i..].starts_with(b"\r\n") {
                            rewrite.edits.push(Edit::Space(i));
                            i += 1;
                        }
                    }
                    _ => i += 1,
                }
            }
        }
        // Each step opens or closes at most one construct.
        cost = cost.saturating_add(((i - start_of_step) as u64) << level.doublings.min(32));
        if cost > MAX_PARSE_COST {
            return Err(LexError::new(start_of_step, TOO_COSTLY));
        }
        levels.truncate(frames.len() + 1);
        if levels.len() <= frames.len()
            && let Some(&outer) = levels.last()
        {
            levels.push(Level {
                operators: 0,
                doublings: outer.doublings + u32::from(outer.operators >= 2),
                ..Level::default()
            });
        }
    }
    match frames.last() {
        None => Ok(rewrite),
        Some(Frame::Quoted { at, .. }) => Err(LexError::new(*at, "unterminated quoted string")),
        Some(Frame::Heredoc { marker, at, .. }) => Err(LexError::new(
            *at,
            format!("unterminated heredoc: its end marker `{marker}` is missing"),
        )),
        Some(Frame::Interpolation { at, .. }) => Err(LexError::new(
            *at,
            "unterminated template interpolation or directive: its closing brace is missing",
        )),
        Some(Frame::Bracket { open, at, .. }) if !stray_close => Err(LexError::new(
            *at,
            format!("unclosed `{}`", char::from(*open)),
        )),
        Some(Frame::Bracket { .. }) => Ok(rewrite),
    }
}

const TOO_COSTLY: &str = "too much nesting after binary operators to parse in reasonable time";

const TOO_MANY_NESTED_KEYS: &str = "too many object keys inside nesting after binary operators \
     to parse in reasonable time";

const TOO_COSTLY_KEYS: &str =
    "too many long or complex keys in one object to parse in reasonable time";

const UNENDED_DIRECTIVE: &str =
    "a template directive is not ended: `%{ endif }` or `%{ endfor }` is missing";

/// How many directives of the innermost template are not yet ended.
fn open_directives(frames: &[Frame]) -> u32 {
    match frames.last() {
        Some(Frame::Quoted { directives, .. } | Frame::Heredoc { directives, .. }) => *directives,
        _ => 0,
    }
}

/// At the first token after a `%{`: counts the directive it starts or ends in the
/// template around it. `hcl-edit` reads the keyword off the front of a longer word.
fn directive_keyword(frames: &mut [Frame], rest: &[u8]) {
    let Some((Frame::Interpolation { head, .. }, outer)) = frames.split_last_mut() else {
        return;
    };
    if !std::mem::replace(head, false) {
        return;
    }
    let Some(Frame::Quoted { directives, .. } | Frame::Heredoc { directives, .. }) =
        outer.last_mut()
    else {
        return;
    };
    if rest.starts_with(b"if") || rest.starts_with(b"for") {
        *directives += 1;
    } else if rest.starts_with(b"endif") || rest.starts_with(b"endfor") {
        *directives = directives.saturating_sub(1);
    }
}

/// The character a backslash escape at the start of `text` stands for, and the length
/// of the escape. `None` if Terraform has no such escape.
pub(crate) fn escape(text: &[u8]) -> Option<(char, usize)> {
    let digits = match text.get(..2)? {
        b"\\n" => return Some(('\n', 2)),
        b"\\r" => return Some(('\r', 2)),
        b"\\t" => return Some(('\t', 2)),
        b"\\\"" => return Some(('"', 2)),
        b"\\\\" => return Some(('\\', 2)),
        b"\\u" => 4,
        b"\\U" => 8,
        _ => return None,
    };
    let hex = text.get(2..2 + digits)?;
    if !hex.iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    let code = u32::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok()?;
    Some((char::from_u32(code)?, 2 + digits))
}

/// Whether an object key is one `hcl-edit` compares as a single string.
fn is_name_or_plain_string(key: &str) -> bool {
    let quoted = key
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'));
    match quoted {
        Some(inner) => !inner.contains('"') && !inner.contains("${") && !inner.contains("%{"),
        // Without the first test, `1-2-3` would pass for a name.
        None if key.starts_with(|c: char| c == '-' || c.is_ascii_digit()) => {
            key.bytes().all(|b| b.is_ascii_digit())
        }
        None => key.bytes().all(is_ident),
    }
}

/// Whether an object that starts like this is a `for` expression, as `hcl-edit` tells.
fn starts_for(rest: &[u8]) -> bool {
    rest.starts_with(b"for")
        && matches!(
            rest.get(3),
            Some(b' ' | b'\t' | b'#' | b'/' | b'\n' | b'\r')
        )
}

/// At a `$` or `%` in a quoted string or heredoc: skips an escaped `$${` or `%%{`,
/// opens an interpolation or directive at `${` or `%{`. Returns the next offset.
fn template_open(bytes: &[u8], i: usize, frames: &mut Vec<Frame>) -> usize {
    let c = bytes[i];
    match (bytes.get(i + 1), bytes.get(i + 2)) {
        (Some(&next), Some(b'{')) if next == c => i + 3,
        (Some(b'{'), _) => {
            frames.push(Frame::Interpolation {
                at: i,
                head: c == b'%',
            });
            i + 2
        }
        _ => i + 1,
    }
}

/// After the `#` or `//` of a line comment: returns the offset of the line feed that
/// ends it. A carriage return that does not start a line break is part of the comment
/// in Terraform; `hcl-edit` would end the comment there, so it is given a space.
fn line_comment(bytes: &[u8], mut i: usize, rewrite: &mut Rewrite) -> usize {
    while i < bytes.len() && bytes[i] != b'\n' {
        if bytes[i] == b'\r' && bytes.get(i + 1) != Some(&b'\n') {
            rewrite.edits.push(Edit::Space(i));
        }
        i += 1;
    }
    i
}

/// At a `.`: rejects what Terraform rejects after it, and returns the next offset.
/// `significant` is whether a line break would end the statement.
fn dot(bytes: &[u8], i: usize, significant: bool) -> Result<usize, LexError> {
    let at = |j: usize| bytes.get(j).copied();
    if bytes[i..].starts_with(b"...") {
        return Ok(i + 3);
    }
    let mut j = i + 1;
    while at(j).is_some_and(is_blank) {
        j += 1;
    }
    if significant
        && (matches!(at(j), Some(b'\n' | b'\r' | b'#'))
            || (at(j) == Some(b'/') && at(j + 1) == Some(b'/')))
    {
        return Err(LexError::new(
            i,
            "an attribute name or an index must follow the dot on the same line",
        ));
    }
    let mut end = i + 1;
    while is_digit(at(end)) {
        end += 1;
    }
    if end > i + 1 && at(end) == Some(b'.') && is_digit(at(end + 1)) {
        return Err(LexError::new(
            i,
            "`.N.M` reads as the number N.M, not as two indexes: write `[N][M]`",
        ));
    }
    Ok(end)
}

/// At a digit: returns the offset after the number. Terraform reads `1.2.3` as one
/// number literal and rejects it.
fn number(bytes: &[u8], start: usize) -> Result<usize, LexError> {
    let at = |j: usize| bytes.get(j).copied();
    let mut i = start;
    while is_digit(at(i)) {
        i += 1;
    }
    if at(i) == Some(b'.') && is_digit(at(i + 1)) {
        i += 1;
        while is_digit(at(i)) {
            i += 1;
        }
    }
    if matches!(at(i), Some(b'e' | b'E')) {
        let mut j = i + 1;
        if matches!(at(j), Some(b'+' | b'-')) {
            j += 1;
        }
        if is_digit(at(j)) {
            while is_digit(at(j)) {
                j += 1;
            }
            i = j;
        }
    }
    if at(i) == Some(b'.') && is_digit(at(i + 1)) {
        return Err(LexError::new(start, "invalid number literal"));
    }
    Ok(i)
}

/// At `<<`: opens a heredoc if a marker and a line break follow. Returns the next
/// offset.
fn heredoc_start<'a>(text: &'a str, i: usize, frames: &mut Vec<Frame<'a>>) -> usize {
    let bytes = text.as_bytes();
    let mut j = i + 2;
    if bytes.get(j) == Some(&b'-') {
        j += 1;
    }
    let marker_start = j;
    while bytes.get(j).copied().is_some_and(is_ident) {
        j += 1;
    }
    if j == marker_start {
        return i + 2;
    }
    let marker = &text[marker_start..j];
    match (bytes.get(j), bytes.get(j + 1)) {
        (Some(b'\n'), _) => j += 1,
        (Some(b'\r'), Some(b'\n')) => j += 2,
        _ => return i + 2,
    }
    frames.push(Frame::Heredoc {
        marker,
        at: i,
        line_start: true,
        first: true,
        directives: 0,
    });
    j
}

/// One step inside a heredoc, at offset `i`. Returns the next offset.
///
/// Terraform ends a heredoc at a line that is, apart from white space of any kind
/// (Unicode white space, trimmed from both ends), the end marker. `hcl-edit` ends it
/// at a marker preceded by spaces or tabs and followed by anything but an identifier
/// character, and never on the first line. Where the two differ, the line is
/// rewritten for `hcl-edit` to the same length, or with one character more.
fn heredoc_step(
    text: &str,
    i: usize,
    frames: &mut Vec<Frame>,
    rewrite: &mut Rewrite,
) -> Result<usize, LexError> {
    let bytes = text.as_bytes();
    let Some(Frame::Heredoc {
        marker,
        line_start,
        first,
        directives,
        ..
    }) = frames.last_mut()
    else {
        return Ok(i + 1);
    };
    if *line_start {
        *line_start = false;
        let was_first = std::mem::replace(first, false);
        let rest = &text[i..];
        let line = rest.find('\n').map_or(rest, |n| &rest[..=n]);
        let lead = line.len() - line.trim_start().len();
        if line.trim() == *marker {
            // `hcl-edit` would read on past the marker, to the end of the directive.
            if *directives > 0 {
                return Err(LexError::new(i + lead, UNENDED_DIRECTIVE));
            }
            if !line.ends_with('\n') {
                return Err(LexError::new(
                    i + lead,
                    format!(
                        "the end marker `{marker}` of the heredoc must be followed by a line break"
                    ),
                ));
            }
            if was_first {
                // Nothing in the heredoc: `hcl-edit` finds the end marker only after a
                // line break, so give it an empty line.
                rewrite.edits.push(Edit::Insert(i, b'\n'));
            }
            // White space `hcl-edit` does not know before and after the marker.
            let after = i + lead + marker.len();
            let trailing = &line[lead + marker.len()..line.len() - 1];
            let trailing = trailing.strip_suffix('\r').unwrap_or(trailing);
            if trailing.contains('\r') {
                return Err(LexError::new(
                    after + trailing.find('\r').unwrap_or(0),
                    "a carriage return must be followed by a line feed",
                ));
            }
            let outer = line[..lead]
                .char_indices()
                .map(|(at, c)| (i + at, c))
                .chain(trailing.char_indices().map(|(at, c)| (after + at, c)));
            for (at, c) in outer {
                if c != ' ' && c != '\t' {
                    rewrite
                        .edits
                        .extend((at..at + c.len_utf8()).map(Edit::Space));
                }
            }
            frames.pop();
            return Ok(i + line.len() - 1);
        }
        let blanks = rest.bytes().take_while(|&b| is_blank(b)).count();
        let end = i + blanks + marker.len();
        if bytes[i + blanks..].starts_with(marker.as_bytes())
            && !bytes.get(end).copied().is_some_and(is_ident)
        {
            // Text follows the marker: Terraform does not end the heredoc here,
            // `hcl-edit` does. Make the line something else for `hcl-edit`.
            rewrite.edits.push(Edit::Insert(end, b'_'));
        }
        return Ok(i);
    }
    match bytes[i] {
        b'\n' => {
            *line_start = true;
            Ok(i + 1)
        }
        b'\r' => {
            if bytes.get(i + 1) == Some(&b'\n') {
                *line_start = true;
                Ok(i + 2)
            } else {
                Err(LexError::new(
                    i,
                    "a carriage return must be followed by a line feed",
                ))
            }
        }
        b'$' | b'%' => Ok(template_open(bytes, i, frames)),
        _ => Ok(i + 1),
    }
}
