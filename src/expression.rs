// SPDX-License-Identifier: Apache-2.0

//! The structure of one expression, for callers that would otherwise scan its text.
//!
//! [`parse_expression`] reads the text of an expression, such as
//! [`crate::Attribute::expression`], and returns it as a tree in which every node has
//! the range of its source. Nothing is evaluated.

use hcl_edit::expr::{Expression, ObjectKey, TraversalOperator, UnaryOperator};
use hcl_edit::structure::Structure;
use hcl_edit::template::{Directive, Element, Template};
use hcl_edit::{Decorated, Ident, Span};
use serde::Serialize;

use crate::{LineIndex, ParseError, Range, check_size, lexical, parse_body, position_error};

/// How deep the tree of [`parse_expression`] may be, the root included. A chain of
/// binary operators, `a + b + c`, is one level for each operator.
pub const MAX_EXPRESSION_DEPTH: usize = 128;

/// One node of an expression.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Expr {
    #[serde(flatten)]
    pub kind: ExprKind,
    /// The node's source. Positions count from the start of the text given to
    /// [`parse_expression`].
    pub range: Range,
}

/// What a node is.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ExprKind {
    /// `null`.
    Null,
    Bool {
        value: bool,
    },
    Number {
        value: f64,
    },
    /// A quoted string without `${` or `%{`, its escapes decoded. An object key
    /// written as a bare name, `{ name = 1 }`, is one too.
    String {
        value: std::string::String,
    },
    /// A quoted string with interpolations or directives, or a heredoc.
    Template {
        heredoc: bool,
        parts: Vec<TemplatePart>,
    },
    /// `[a, b]`.
    Tuple {
        items: Vec<Expr>,
    },
    /// `{ key = value }`, the items as written: a key that is repeated is listed each
    /// time, and Terraform takes the last.
    Object {
        items: Vec<ObjectItem>,
    },
    /// A name, such as `var` or `each`.
    Variable {
        name: std::string::String,
    },
    /// `root.a["b"][0].*`: the steps are applied to the root in order.
    Traversal {
        root: Box<Expr>,
        steps: Vec<TraversalStep>,
    },
    /// `name(args)`. `expand_final` is true for `name(list...)`.
    Call {
        name: std::string::String,
        args: Vec<Expr>,
        expand_final: bool,
    },
    Parentheses {
        expression: Box<Expr>,
    },
    Conditional {
        condition: Box<Expr>,
        true_result: Box<Expr>,
        false_result: Box<Expr>,
    },
    /// `-a` or `!a`.
    Unary {
        operator: std::string::String,
        operand: Box<Expr>,
    },
    Binary {
        operator: std::string::String,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    /// `[for k, v in c : value if condition]`, or with a `key`,
    /// `{for k, v in c : key => value... if condition}`.
    For {
        key_var: Option<std::string::String>,
        value_var: std::string::String,
        collection: Box<Expr>,
        key: Option<Box<Expr>>,
        value: Box<Expr>,
        grouping: bool,
        condition: Option<Box<Expr>>,
    },
}

/// One `key = value` of an object.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ObjectItem {
    pub key: Expr,
    pub value: Expr,
    /// From the start of the key to the end of the value.
    pub range: Range,
}

/// One step of a traversal.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TraversalStep {
    /// `.name`.
    Attr {
        name: std::string::String,
        range: Range,
    },
    /// `[key]`, or the legacy `.0`. A literal index has a `number` or `string` key.
    Index { key: Box<Expr>, range: Range },
    /// `.*`, or `[*]` when `full`.
    Splat { full: bool, range: Range },
}

/// A piece of a template.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TemplatePart {
    /// Text. In a quoted string the escapes are decoded; in a heredoc it is the text
    /// as written, with the indentation `<<-` would remove. The `~` of a neighbouring
    /// `${~` or `%{~` is not applied.
    Literal {
        value: std::string::String,
        range: Range,
    },
    /// `${ expression }`.
    Interpolation { expression: Box<Expr>, range: Range },
    /// `%{ if }`, with the parts of each branch.
    If {
        condition: Box<Expr>,
        then: Vec<TemplatePart>,
        #[serde(rename = "else")]
        otherwise: Vec<TemplatePart>,
        range: Range,
    },
    /// `%{ for }`.
    For {
        key_var: Option<std::string::String>,
        value_var: std::string::String,
        collection: Box<Expr>,
        parts: Vec<TemplatePart>,
        range: Range,
    },
}

/// What is put before the expression so that it is read as an attribute's value, with
/// every check [`crate::parse`] makes.
const PREFIX: &str = "_=";

/// Parses the text of one expression, as [`crate::Attribute::expression`] gives it.
///
/// It accepts what [`crate::parse`] accepts as an attribute's value and fails in the
/// same way, with the line and column in `source`. A source over
/// [`crate::MAX_SOURCE_BYTES`], or a tree deeper than [`MAX_EXPRESSION_DEPTH`], is an
/// error.
pub fn parse_expression(source: &str) -> Result<Expr, ParseError> {
    check_size(source)?;
    // A heredoc's end marker needs a line break after it, which an attribute's
    // expression does not have.
    let text = format!("{PREFIX}{source}\n");
    let fail =
        |at: usize, message: &str| position_error(source, at.saturating_sub(PREFIX.len()), message);
    let (body, rewrite) = parse_body(&text).map_err(|(at, message)| fail(at, &message))?;
    let mut structures = body.iter();
    let (first, second) = (structures.next(), structures.next());
    let (Some(Structure::Attribute(attribute)), None) = (first, second) else {
        // Where what follows the expression starts.
        let at = second.and_then(Span::span).map_or(0, |span| {
            rewrite.original(span.start).saturating_sub(PREFIX.len())
        });
        return Err(position_error(
            source,
            at,
            "the source is not one expression",
        ));
    };
    let index = LineIndex::new(source, 0);
    let tree = Tree {
        source,
        index,
        rewrite,
    };
    tree.expr(&attribute.value, 1)
}

struct Tree<'a> {
    source: &'a str,
    index: LineIndex,
    rewrite: lexical::Rewrite,
}

type Bytes = std::ops::Range<usize>;

impl Tree<'_> {
    /// The range in the source of a span of the parsed text.
    fn span(&self, node: &impl Span) -> Result<Bytes, ParseError> {
        let span = node.span().ok_or_else(|| {
            position_error(
                self.source,
                0,
                "the parser returned an expression without a position",
            )
        })?;
        let span = self.rewrite.original_range(span);
        let shift = |at: usize| at.saturating_sub(PREFIX.len()).min(self.source.len());
        Ok(shift(span.start)..shift(span.end))
    }

    fn range(&self, node: &impl Span) -> Result<Range, ParseError> {
        Ok(self.index.range(self.span(node)?))
    }

    fn boxed(&self, expr: &Expression, depth: usize) -> Result<Box<Expr>, ParseError> {
        self.expr(expr, depth).map(Box::new)
    }

    /// Fails when `depth` is over the limit. `at` is where in the parsed text.
    fn check_depth(&self, depth: usize, at: Option<Bytes>) -> Result<(), ParseError> {
        if depth <= MAX_EXPRESSION_DEPTH {
            return Ok(());
        }
        let at = at.map_or(0, |span| {
            self.rewrite
                .original(span.start)
                .saturating_sub(PREFIX.len())
        });
        Err(position_error(
            self.source,
            at,
            &format!("the expression is nested more than {MAX_EXPRESSION_DEPTH} deep"),
        ))
    }

    fn expr(&self, expr: &Expression, depth: usize) -> Result<Expr, ParseError> {
        self.check_depth(depth, expr.span())?;
        let next = depth + 1;
        let kind = match expr {
            // Inside a chain of binary operators only the whole chain has a span: a
            // node in it reaches from its left operand to its right.
            Expression::BinaryOp(op) => {
                let left = self.boxed(&op.lhs_expr, next)?;
                let right = self.boxed(&op.rhs_expr, next)?;
                let range = Range {
                    start: left.range.start,
                    end: right.range.end,
                };
                return Ok(Expr {
                    kind: ExprKind::Binary {
                        operator: op.operator.value().as_str().to_owned(),
                        left,
                        right,
                    },
                    range,
                });
            }
            Expression::Null(_) => ExprKind::Null,
            Expression::Bool(value) => ExprKind::Bool {
                value: *value.value(),
            },
            Expression::Number(value) => ExprKind::Number {
                value: value
                    .value()
                    .as_f64()
                    .ok_or_else(|| position_error(self.source, 0, "a number is out of range"))?,
            },
            Expression::String(value) => ExprKind::String {
                value: value.value().clone(),
            },
            Expression::StringTemplate(template) => ExprKind::Template {
                heredoc: false,
                parts: self.parts(template.iter(), Text::Quoted, next)?,
            },
            Expression::HeredocTemplate(heredoc) => ExprKind::Template {
                heredoc: true,
                parts: self.parts(heredoc.template.iter(), Text::Heredoc, next)?,
            },
            Expression::Array(array) => ExprKind::Tuple {
                items: array
                    .iter()
                    .map(|item| self.expr(item, next))
                    .collect::<Result<_, _>>()?,
            },
            Expression::Object(object) => {
                let mut items = Vec::new();
                for (key, value) in object.iter() {
                    let key = match key {
                        ObjectKey::Ident(ident) => Expr {
                            kind: ExprKind::String {
                                value: ident.value().as_str().to_owned(),
                            },
                            range: self.range(ident)?,
                        },
                        ObjectKey::Expression(expr) => as_key(self.expr(expr, next)?),
                    };
                    let value = self.expr(value.expr(), next)?;
                    let range = Range {
                        start: key.range.start,
                        end: value.range.end,
                    };
                    items.push(ObjectItem { key, value, range });
                }
                ExprKind::Object { items }
            }
            Expression::Variable(name) => ExprKind::Variable {
                name: name.value().as_str().to_owned(),
            },
            Expression::Traversal(traversal) => ExprKind::Traversal {
                root: self.boxed(&traversal.expr, next)?,
                steps: traversal
                    .operators
                    .iter()
                    .map(|op| self.step(op, next))
                    .collect::<Result<_, _>>()?,
            },
            Expression::FuncCall(call) => ExprKind::Call {
                name: call
                    .name
                    .namespace
                    .iter()
                    .chain([&call.name.name])
                    .map(|part| part.value().as_str())
                    .collect::<Vec<_>>()
                    .join("::"),
                args: call
                    .args
                    .iter()
                    .map(|arg| self.expr(arg, next))
                    .collect::<Result<_, _>>()?,
                expand_final: call.args.expand_final(),
            },
            Expression::Parenthesis(parens) => ExprKind::Parentheses {
                expression: self.boxed(parens.inner(), next)?,
            },
            Expression::Conditional(conditional) => ExprKind::Conditional {
                condition: self.boxed(&conditional.cond_expr, next)?,
                true_result: self.boxed(&conditional.true_expr, next)?,
                false_result: self.boxed(&conditional.false_expr, next)?,
            },
            Expression::UnaryOp(op) => ExprKind::Unary {
                operator: match op.operator.value() {
                    UnaryOperator::Neg => "-",
                    UnaryOperator::Not => "!",
                }
                .to_owned(),
                operand: self.boxed(&op.expr, next)?,
            },
            Expression::ForExpr(for_expr) => ExprKind::For {
                key_var: name_of(for_expr.intro.key_var.as_ref()),
                value_var: for_expr.intro.value_var.value().as_str().to_owned(),
                collection: self.boxed(&for_expr.intro.collection_expr, next)?,
                key: for_expr
                    .key_expr
                    .as_ref()
                    .map(|key| self.boxed(key, next))
                    .transpose()?,
                value: self.boxed(&for_expr.value_expr, next)?,
                grouping: for_expr.grouping,
                condition: for_expr
                    .cond
                    .as_ref()
                    .map(|cond| self.boxed(&cond.expr, next))
                    .transpose()?,
            },
        };
        Ok(Expr {
            kind,
            range: self.range(expr)?,
        })
    }

    fn step(
        &self,
        op: &Decorated<TraversalOperator>,
        depth: usize,
    ) -> Result<TraversalStep, ParseError> {
        let range = self.range(op)?;
        Ok(match op.value() {
            TraversalOperator::GetAttr(name) => TraversalStep::Attr {
                name: name.value().as_str().to_owned(),
                range,
            },
            TraversalOperator::Index(key) => TraversalStep::Index {
                key: self.boxed(key, depth)?,
                range,
            },
            #[allow(clippy::cast_precision_loss)]
            TraversalOperator::LegacyIndex(index) => {
                // The digits end the step, after the dot.
                let span = self.span(op)?;
                let digits = self.source[span.clone()]
                    .trim_end_matches(|c: char| c.is_ascii_digit())
                    .len();
                TraversalStep::Index {
                    key: Box::new(Expr {
                        kind: ExprKind::Number {
                            value: *index.value() as f64,
                        },
                        range: self.index.range(span.start + digits..span.end),
                    }),
                    range,
                }
            }
            TraversalOperator::AttrSplat(_) => TraversalStep::Splat { full: false, range },
            TraversalOperator::FullSplat(_) => TraversalStep::Splat { full: true, range },
        })
    }

    fn parts<'t>(
        &self,
        elements: impl Iterator<Item = &'t Element>,
        text_kind: Text,
        depth: usize,
    ) -> Result<Vec<TemplatePart>, ParseError> {
        let mut parts = Vec::new();
        for element in elements {
            self.check_depth(depth, element.span())?;
            let span = self.span(element)?;
            let range = self.index.range(span.clone());
            let next = depth + 1;
            let inside = match text_kind {
                Text::Heredoc => Text::Heredoc,
                Text::Quoted | Text::QuotedDirective => Text::QuotedDirective,
            };
            let nested = |template: &Template| self.parts(template.iter(), inside, next);
            parts.push(match element {
                Element::Literal(text) => {
                    // The line an empty heredoc is given so that it can be read.
                    if span.is_empty() {
                        continue;
                    }
                    let value = match text_kind {
                        Text::Heredoc => self.source[span].to_owned(),
                        Text::Quoted => text.value().clone(),
                        Text::QuotedDirective => decoded(text.value()),
                    };
                    TemplatePart::Literal { value, range }
                }
                Element::Interpolation(interpolation) => TemplatePart::Interpolation {
                    expression: self.boxed(&interpolation.expr, next)?,
                    range,
                },
                Element::Directive(directive) => match &**directive {
                    Directive::If(directive) => TemplatePart::If {
                        condition: self.boxed(&directive.if_expr.cond_expr, next)?,
                        then: nested(&directive.if_expr.template)?,
                        otherwise: match &directive.else_expr {
                            Some(otherwise) => nested(&otherwise.template)?,
                            None => Vec::new(),
                        },
                        range,
                    },
                    Directive::For(directive) => {
                        let for_expr = &directive.for_expr;
                        TemplatePart::For {
                            key_var: name_of(for_expr.key_var.as_ref()),
                            value_var: for_expr.value_var.value().as_str().to_owned(),
                            collection: self.boxed(&for_expr.collection_expr, next)?,
                            parts: nested(&for_expr.template)?,
                            range,
                        }
                    }
                },
            });
        }
        Ok(parts)
    }
}

/// Where the literals of a template are, which says what `hcl-edit` has done to them.
#[derive(Clone, Copy)]
enum Text {
    /// A heredoc: taken from the source.
    Heredoc,
    /// A quoted string: its escapes are decoded.
    Quoted,
    /// A directive in a quoted string: its escapes are as written.
    QuotedDirective,
}

/// `text` with its backslash escapes decoded. The scan has refused any other
/// backslash.
fn decoded(mut text: &str) -> std::string::String {
    let mut out = std::string::String::with_capacity(text.len());
    while let Some(at) = text.find('\\') {
        out.push_str(&text[..at]);
        let (c, length) = lexical::escape(&text.as_bytes()[at..]).unwrap_or(('\\', 1));
        out.push(c);
        text = &text[at + length..];
    }
    out.push_str(text);
    out
}

/// Takes off the prefix that told a repeated key apart (see
/// [`lexical::with_unique_keys`]): the leftmost operand, which alone has no source.
fn as_key(expr: Expr) -> Expr {
    let mut prefixed = false;
    let key = without_prefix(expr, &mut prefixed);
    // A bare name is a string, as it is without the prefix.
    match key.kind {
        ExprKind::Variable { name } if prefixed => Expr {
            kind: ExprKind::String { value: name },
            range: key.range,
        },
        _ => key,
    }
}

fn without_prefix(mut expr: Expr, prefixed: &mut bool) -> Expr {
    match expr.kind {
        ExprKind::Binary {
            operator,
            left,
            right,
        } => {
            if left.range.start == left.range.end {
                *prefixed = true;
                return *right;
            }
            let left = Box::new(without_prefix(*left, prefixed));
            expr.range.start = left.range.start;
            expr.kind = ExprKind::Binary {
                operator,
                left,
                right,
            };
        }
        ExprKind::Conditional {
            condition,
            true_result,
            false_result,
        } => {
            let condition = Box::new(without_prefix(*condition, prefixed));
            expr.range.start = condition.range.start;
            expr.kind = ExprKind::Conditional {
                condition,
                true_result,
                false_result,
            };
        }
        _ => {}
    }
    expr
}

fn name_of(ident: Option<&Decorated<Ident>>) -> Option<std::string::String> {
    ident.map(|ident| ident.value().as_str().to_owned())
}
