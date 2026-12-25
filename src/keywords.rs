// SPDX-License-Identifier: Apache-2.0

//! The words of a `for` expression and of template directives. Terraform reads each
//! as a whole word; `hcl-edit` also takes it as the start of a longer one, reading
//! `[for k invar.l : 1]` as `in var.l`. The tree it builds is checked for that.

use hcl_edit::Span;
use hcl_edit::expr::{Array, ForCond, ForIntro, Object};
use hcl_edit::structure::Body;
use hcl_edit::template::{ForTemplateExpr, IfTemplateExpr};
use hcl_edit::visit::{self, Visit};

use crate::lexical::{Rewrite, is_ident};

/// Fails, with an offset in `text`, where `body` holds something Terraform reads as
/// another word than `hcl-edit` did. `body` was parsed from `text` as `rewrite` says.
pub(crate) fn check(body: &Body, text: &str, rewrite: &Rewrite) -> Result<(), (usize, String)> {
    let mut check = Check {
        text,
        rewrite,
        error: None,
    };
    check.visit_body(body);
    check.error.map_or(Ok(()), Err)
}

struct Check<'a> {
    text: &'a str,
    rewrite: &'a Rewrite,
    error: Option<(usize, String)>,
}

impl Check<'_> {
    fn fail(&mut self, at: usize, message: String) {
        self.error.get_or_insert((at, message));
    }

    /// `node` follows `keyword`: fails if the two run together into one word.
    fn apart(&mut self, node: &impl Span, keyword: &str) {
        let Some(span) = node.span() else { return };
        let at = self.rewrite.original(span.start);
        if self.text[..at].ends_with(keyword)
            && self.text[at..].bytes().next().is_some_and(is_ident)
        {
            self.fail(
                at - keyword.len(),
                format!("expected the keyword `{keyword}`: put a space after it"),
            );
        }
    }

    /// The first item of `[...]` or `{...}` cannot be the word `for`: Terraform
    /// reads a `for` expression there.
    fn not_for(&mut self, node: &impl Span) {
        let Some(span) = node.span() else { return };
        let at = self.rewrite.original(span.start);
        let after = self.text[at..].strip_prefix("for");
        if after.is_some_and(|rest| !rest.bytes().next().is_some_and(is_ident)) {
            self.fail(at, "invalid `for` expression".to_owned());
        }
    }
}

impl Visit for Check<'_> {
    fn visit_array(&mut self, node: &Array) {
        if let Some(first) = node.iter().next() {
            self.not_for(first);
        }
        visit::visit_array(self, node);
    }

    fn visit_object(&mut self, node: &Object) {
        if let Some((key, _)) = node.iter().next() {
            self.not_for(key);
        }
        visit::visit_object(self, node);
    }

    fn visit_for_intro(&mut self, node: &ForIntro) {
        self.apart(&node.collection_expr, "in");
        visit::visit_for_intro(self, node);
    }

    fn visit_for_cond(&mut self, node: &ForCond) {
        self.apart(&node.expr, "if");
        visit::visit_for_cond(self, node);
    }

    fn visit_if_template_expr(&mut self, node: &IfTemplateExpr) {
        self.apart(&node.cond_expr, "if");
        visit::visit_if_template_expr(self, node);
    }

    fn visit_for_template_expr(&mut self, node: &ForTemplateExpr) {
        // `%{forx in y}`: the first name follows `for`.
        self.apart(node.key_var.as_ref().unwrap_or(&node.value_var), "for");
        self.apart(&node.collection_expr, "in");
        visit::visit_for_template_expr(self, node);
    }
}
