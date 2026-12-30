// SPDX-License-Identifier: Apache-2.0

use arkwarden_hcl_parser::{parse, parse_expression};

const SOURCE: &str = r#"# leading comment
locals {
  région = "été" # a comment after
}

resource "aws_s3_bucket" "logs" {
  bucket = "${local.name}-logs"
  tags = {
    Name = "logs"
  }

  lifecycle {
    prevent_destroy = true
  }
}

module network {
  source = "./network"
  policy = <<-EOT
    { "a": "}" }
  EOT
}
"#;

fn slice(source: &str, start: u32, end: u32) -> String {
    let units: Vec<u16> = source.encode_utf16().collect();
    String::from_utf16(&units[start as usize..end as usize]).unwrap()
}

#[test]
fn blocks_labels_and_nesting() {
    let doc = parse(SOURCE).unwrap();
    let kinds: Vec<_> = doc
        .blocks
        .iter()
        .map(|b| (b.kind.as_str(), b.labels.clone()))
        .collect();
    assert_eq!(
        kinds,
        vec![
            ("locals", vec![]),
            (
                "resource",
                vec!["aws_s3_bucket".to_owned(), "logs".to_owned()]
            ),
            ("module", vec!["network".to_owned()]),
        ]
    );
    let bucket = &doc.blocks[1];
    let names: Vec<_> = bucket.attributes.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["bucket", "tags"]);
    assert_eq!(bucket.blocks.len(), 1);
    assert_eq!(bucket.blocks[0].kind, "lifecycle");
    assert_eq!(bucket.blocks[0].attributes[0].expression, "true");
}

#[test]
fn expressions_are_source_text() {
    let doc = parse(SOURCE).unwrap();
    let bucket = &doc.blocks[1];
    assert_eq!(bucket.attributes[0].expression, r#""${local.name}-logs""#);
    assert_eq!(
        bucket.attributes[1].expression,
        "{\n    Name = \"logs\"\n  }"
    );
    // A brace inside a heredoc does not end the block.
    let module = &doc.blocks[2];
    assert_eq!(module.attributes.len(), 2);
    assert!(module.attributes[1].expression.starts_with("<<-EOT"));
}

#[test]
fn positions_are_lines_and_utf16_offsets() {
    let doc = parse(SOURCE).unwrap();
    let locals = &doc.blocks[0];
    assert_eq!(locals.range.start.line, 2);
    assert_eq!(locals.range.start.column, 1);
    assert_eq!(locals.range.end.line, 4);

    let attr = &locals.attributes[0];
    assert_eq!(attr.name, "région");
    assert_eq!(attr.name_range.start.line, 3);
    assert_eq!(attr.name_range.start.column, 3);
    // Columns count UTF-16 units: "région = " is 9 units, so the value starts at 12.
    assert_eq!(attr.expression_range.start.column, 12);
    let r = attr.expression_range;
    assert_eq!(slice(SOURCE, r.start.offset, r.end.offset), "\"été\"");
    assert_eq!(
        &SOURCE[r.start.byte as usize..r.end.byte as usize],
        "\"été\""
    );

    let bucket = &doc.blocks[1];
    assert_eq!(bucket.range.start.line, 6);
    assert_eq!(bucket.range.end.line, 15);
    let whole = slice(SOURCE, bucket.range.start.offset, bucket.range.end.offset);
    assert!(whole.starts_with("resource \"aws_s3_bucket\" \"logs\" {"));
    assert!(whole.ends_with('}'));
    let label = bucket.label_ranges[1];
    assert_eq!(
        slice(SOURCE, label.start.offset, label.end.offset),
        "\"logs\""
    );
    assert_eq!(bucket.blocks[0].range.start.line, 12);
}

#[test]
fn top_level_attributes() {
    let doc = parse("a = 1\nb = [1, 2]\n").unwrap();
    assert!(doc.blocks.is_empty());
    let pairs: Vec<_> = doc
        .attributes
        .iter()
        .map(|a| (a.name.as_str(), a.expression.as_str()))
        .collect();
    assert_eq!(pairs, [("a", "1"), ("b", "[1, 2]")]);
}

#[test]
fn errors_carry_a_location() {
    let err = parse("resource \"a\" \"b\" {\n  x = \n}\n").unwrap_err();
    assert!(err.line >= 2, "{err}");
    assert!(!err.message.is_empty());
}

#[test]
fn empty_source() {
    let doc = parse("").unwrap();
    assert!(doc.attributes.is_empty() && doc.blocks.is_empty());
}

#[test]
fn serialises_with_type_key() {
    let doc = parse("terraform {}\n").unwrap();
    let json = serde_json::to_value(&doc).unwrap();
    assert_eq!(json["blocks"][0]["type"], "terraform");
}

#[test]
fn a_byte_order_mark_is_accepted_and_takes_no_column() {
    let source = "\u{feff}variable \"a\" {\n  default = 1\n}\n";
    let doc = parse(source).unwrap();
    let block = &doc.blocks[0];
    assert_eq!(block.kind, "variable");
    // Terraform's parser reports the block at line 1, column 1, byte 3.
    assert_eq!(block.range.start.line, 1);
    assert_eq!(block.range.start.column, 1);
    assert_eq!(block.range.start.byte, 3);
    // `offset` counts the mark as one UTF-16 unit, so slicing the source still works.
    assert_eq!(block.range.start.offset, 1);
    assert_eq!(
        slice(source, block.range.start.offset, block.range.end.offset),
        "variable \"a\" {\n  default = 1\n}"
    );
    let attr = &block.attributes[0];
    assert_eq!(attr.expression, "1");
    assert_eq!(
        &source[attr.expression_range.start.byte as usize..attr.expression_range.end.byte as usize],
        "1"
    );
    assert_eq!(attr.name_range.start.line, 2);
    assert_eq!(attr.name_range.start.column, 3);
}

#[test]
fn a_mark_that_is_not_first_is_an_error() {
    assert!(parse("a = 1\n\u{feff}b = 2\n").is_err());
}

#[test]
fn nesting_deeper_than_64_is_an_error_not_a_crash() {
    // The parser underneath stops at 64 levels; Terraform's own parser does not.
    // Pin the behaviour: an error with a location, never a panic or a stack overflow.
    let depth = 100;
    let mut source = String::new();
    for _ in 0..depth {
        source.push_str("a {\n");
    }
    for _ in 0..depth {
        source.push_str("}\n");
    }
    let err = parse(&source).unwrap_err();
    assert!(err.line >= 1 && !err.message.is_empty(), "{err}");

    let mut expr = String::from("x = ");
    expr.push_str(&"(".repeat(depth));
    expr.push('1');
    expr.push_str(&")".repeat(depth));
    assert!(parse(&expr).is_err());

    // A realistic depth is fine.
    let mut shallow = String::new();
    for _ in 0..20 {
        shallow.push_str("a {\n");
    }
    for _ in 0..20 {
        shallow.push_str("}\n");
    }
    assert!(parse(&shallow).is_ok());
}

#[test]
fn astral_characters_count_two_utf16_units() {
    // Each emoji is one code point, four UTF-8 bytes and two UTF-16 units.
    let source = "a = \"😀😀\" # 😀\nb = 1\n";
    let doc = parse(source).unwrap();
    let a = &doc.attributes[0];
    assert_eq!(a.expression, "\"😀😀\"");
    // `a = ` is 4 units, so the value starts at column 5 and is 6 units long.
    assert_eq!(a.expression_range.start.column, 5);
    assert_eq!(a.expression_range.end.column, 11);
    assert_eq!(a.expression_range.end.offset, 10);
    assert_eq!(a.expression_range.end.byte, 14);
    let b = &doc.attributes[1];
    assert_eq!(b.name_range.start.line, 2);
    assert_eq!(b.name_range.start.column, 1);
    // `a = "😀😀" # 😀\n` is 16 UTF-16 units and 22 bytes.
    assert_eq!(b.name_range.start.offset, 16);
    assert_eq!(b.name_range.start.byte, 22);
    assert_eq!(
        slice(source, b.range.start.offset, b.range.end.offset),
        "b = 1"
    );
}

#[test]
fn the_end_of_a_range_after_an_astral_character_is_in_utf16_units() {
    let source = "x { y = \"😀\" }\n";
    let doc = parse(source).unwrap();
    let block = &doc.blocks[0];
    let y = &block.attributes[0];
    // `x { y = ` is 8 units; the quoted emoji is 4 units (6 bytes more than 2 quotes).
    assert_eq!(y.expression_range.start.column, 9);
    assert_eq!(y.expression_range.end.column, 13);
    assert_eq!(y.expression_range.end.offset, 12);
    assert_eq!(y.expression_range.end.byte, 14);
    // The brace is at column 14, so the block ends, exclusive, at column 15.
    assert_eq!(block.range.end.column, 15);
    assert_eq!(block.range.end.offset, 14);
    assert_eq!(block.range.end.byte, 16);
}

#[test]
fn crlf_line_endings_count_one_line_each() {
    let source = "a = 1\r\nb {\r\n  c = \"x\"\r\n}\r\n";
    let doc = parse(source).unwrap();
    assert_eq!(doc.attributes[0].expression, "1");
    let b = &doc.blocks[0];
    assert_eq!(b.range.start.line, 2);
    assert_eq!(b.range.end.line, 4);
    let c = &b.attributes[0];
    assert_eq!(c.name_range.start.line, 3);
    assert_eq!(c.name_range.start.column, 3);
    assert_eq!(c.expression, "\"x\"");
    assert_eq!(
        slice(source, c.range.start.offset, c.range.end.offset),
        "c = \"x\""
    );
}

#[test]
fn heredoc_expressions_span_their_lines_and_end_markers() {
    let source = "a = <<-EOT\n  one\n  two\n  EOT\nb = 1\n";
    let doc = parse(source).unwrap();
    let a = &doc.attributes[0];
    assert_eq!(a.expression, "<<-EOT\n  one\n  two\n  EOT");
    assert_eq!(a.expression_range.start.line, 1);
    assert_eq!(a.expression_range.start.column, 5);
    assert_eq!(a.expression_range.end.line, 4);
    assert_eq!(a.expression_range.end.column, 6);
    assert_eq!(doc.attributes[1].name_range.start.line, 5);
}

#[test]
fn labels_are_unquoted_and_their_ranges_keep_the_quotes() {
    let source = "resource \"a\\\"b\" \"\\u00e9\" bare {}\n";
    let doc = parse(source).unwrap();
    let block = &doc.blocks[0];
    assert_eq!(block.labels, ["a\"b", "é", "bare"]);
    let written: Vec<_> = block
        .label_ranges
        .iter()
        .map(|r| slice(source, r.start.offset, r.end.offset))
        .collect();
    assert_eq!(written, ["\"a\\\"b\"", "\"\\u00e9\"", "bare"]);
}

fn error_of(source: &str) -> arkwarden_hcl_parser::ParseError {
    parse(source).expect_err("the source should be rejected")
}

#[test]
fn a_line_break_in_a_quoted_string_is_an_error_at_the_line_break() {
    let err =
        error_of("resource \"r\" \"n\" {\n  description = \"first line\n  second line\"\n}\n");
    assert_eq!((err.line, err.column), (2, 28), "{err}");
    assert!(err.message.contains("line break"), "{err}");
    // Not even where a missing quote would swallow the next attribute.
    assert!(parse("a = \"x\r\ny\"\nb = 1\n").is_err());
    assert!(parse("a = \"x\ry\"\n").is_err());
    // A line break inside `${ }` is fine; one in the literal text around it is not.
    assert!(parse("a = \"${\n  x\n}\"\n").is_ok());
    assert!(parse("a = \"${x}\ny\"\n").is_err());
    assert!(parse("a = \"%{ if x }a\nb%{ endif }\"\n").is_err());
    assert!(parse("a = \"$${\nx\"\n").is_err());
}

#[test]
fn a_line_break_in_a_label_is_an_error() {
    let err = error_of("resource \"a\nb\" \"n\" {}\n");
    assert_eq!((err.line, err.column), (1, 12), "{err}");
}

#[test]
fn a_heredoc_end_marker_needs_a_line_break_after_it() {
    let err = error_of("a = <<EOT\nhi\nEOT");
    assert_eq!(err.line, 3, "{err}");
    assert!(err.message.contains("line break"), "{err}");
    assert!(parse("a = <<EOT\nhi\nEOT  ").is_err());
    assert!(parse("a = f(<<EOT\nhi\nEOT)\n").is_err());
    // A last line break is not needed when the file ends with one.
    assert!(parse("a = <<EOT\nhi\nEOT\n").is_ok());
    assert!(parse("a = <<EOT\r\nhi\r\nEOT\r\n").is_ok());
}

#[test]
fn a_heredoc_ends_where_terraform_ends_it() {
    // Empty, so `hcl-edit` alone would run on to the next end marker.
    let source = "a = <<EOT\nEOT\nb = <<EOT\nx\nEOT\nc = <<EOT\n  EOT\nd = 1\n";
    let doc = parse(source).unwrap();
    let found: Vec<_> = doc
        .attributes
        .iter()
        .map(|a| (a.name.as_str(), a.expression.as_str()))
        .collect();
    assert_eq!(
        found,
        [
            ("a", "<<EOT\nEOT"),
            ("b", "<<EOT\nx\nEOT"),
            ("c", "<<EOT\n  EOT"),
            ("d", "1"),
        ]
    );
    assert_eq!(doc.attributes[3].name_range.start.line, 8);
    // A line with text after the marker is text, and one with white space of any
    // kind around the marker is the end.
    let source = "a = <<EOT\nEOT # not the end\nEOT)\n\u{a0}EOT\u{a0}\nb = 1\n";
    let doc = parse(source).unwrap();
    assert_eq!(
        doc.attributes[0].expression,
        "<<EOT\nEOT # not the end\nEOT)\n\u{a0}EOT\u{a0}"
    );
    assert_eq!(doc.attributes[1].name, "b");
    // The end marker's line is the end of the expression, white space included.
    let doc = parse("a = <<EOT\nx\nEOT  \nb = 1\n").unwrap();
    assert_eq!(doc.attributes[0].expression, "<<EOT\nx\nEOT  ");
    assert_eq!(doc.attributes[0].expression_range.end.column, 6);
    // An end marker that ends nothing is an error, as in Terraform.
    assert!(parse("a = <<EOT\n  EOT\nEOT\n").is_err());
}

#[test]
fn a_dot_needs_a_name_or_an_index_after_it() {
    let err = error_of("a = x.\nb\nc = 1\n");
    assert_eq!((err.line, err.column), (1, 6), "{err}");
    assert!(parse("a = x. # c\nb\n").is_err());
    // Where line breaks do not end the statement, they are white space.
    assert!(parse("a = [x.\nb]\n").is_ok());
    assert!(parse("a = f(x.\nb)\n").is_ok());
    assert!(parse("a = f(x...\n)\n").is_ok());
    // `0.1` is one number, so `x.0.1` is not two indexes.
    let err = error_of("a = x.0.1\n");
    assert_eq!((err.line, err.column), (1, 6), "{err}");
    assert!(parse("a = x.0.b\n").is_ok());
    assert!(parse("a = x[0].1\n").is_ok());
    assert!(parse("a = 1.2.3\n").is_err());
}

#[test]
fn a_carriage_return_must_start_a_line_break() {
    assert!(parse("a = 1\rb = 2\n").is_err());
    assert!(parse("\rb = 2\n").is_err());
    assert!(parse("a = [1,\r2]\n").is_err());
    assert!(parse("a = 1\r").is_err());
    assert!(parse("a = <<EOT\nx\ry\nEOT\n").is_err());
    let err = error_of("a = 1\nb = 2\rc = 3\n");
    assert_eq!((err.line, err.column), (2, 6), "{err}");
    assert!(parse("a = 1\r\nb = 2\r\n").is_ok());
    // In a comment it is text, as in Terraform: the rest of the line is the comment.
    let doc = parse("# one\rb = 1\nc = 2 // two\rd = 3\n/* three\r four */ e = 4\n").unwrap();
    let names: Vec<_> = doc.attributes.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["c", "e"]);
    assert_eq!(doc.attributes[0].name_range.start.line, 2);
    assert_eq!(doc.attributes[1].name_range.start.line, 3);
    assert_eq!(doc.attributes[1].name_range.start.column, 19);
}

#[test]
fn json_syntax_is_named_as_such() {
    let err = error_of("{\"resource\": {}}\n");
    assert_eq!((err.line, err.column), (1, 1), "{err}");
    assert!(err.message.contains("JSON"), "{err}");
    let err = error_of("\n  {\"resource\": {}}\n");
    assert_eq!((err.line, err.column), (2, 3), "{err}");
}

#[test]
fn error_positions_are_utf16_columns_where_the_problem_is() {
    // The emoji is two UTF-16 units, so the `@` is at column 10, not 9.
    let err = error_of("a = \"😀\" @\n");
    assert_eq!((err.line, err.column), (1, 10), "{err}");
    // An unterminated construct is reported where it starts, not at the statement.
    let err = error_of("a = 1\nb = {\n  x = 1\n");
    assert_eq!((err.line, err.column), (2, 5), "{err}");
    assert!(err.message.contains("unclosed `{`"), "{err}");
    let err = error_of("a = 1\nb = (1 +\n");
    assert_eq!((err.line, err.column), (2, 5), "{err}");
    let err = error_of("a = 1\nb = [\n  \"x\",\n");
    assert_eq!((err.line, err.column), (2, 5), "{err}");
    let err = error_of("a = 1\n/* nope\n b = 2\n");
    assert_eq!((err.line, err.column), (2, 1), "{err}");
    assert!(err.message.contains("comment"), "{err}");
    let err = error_of("a = 1\nb = <<EOT\nhello\nworld\n");
    assert_eq!((err.line, err.column), (2, 5), "{err}");
    assert!(err.message.contains("EOT"), "{err}");
    let err = error_of("a = 1\nb = \"abc");
    assert_eq!((err.line, err.column), (2, 5), "{err}");
    let err = error_of("a = 1\nb = \"x${y\n");
    assert_eq!((err.line, err.column), (2, 7), "{err}");
    // After a rewritten empty heredoc the line is still the line in the source.
    let err = error_of("a = <<EOT\nEOT\nb = = 1\n");
    assert_eq!(err.line, 3, "{err}");
}

#[test]
fn ranges_after_a_rewritten_heredoc_are_where_the_source_has_them() {
    let source = "a = <<EOT\nEOT\nb = <<EOT\n  EOT\nc = \"é\"\n";
    let doc = parse(source).unwrap();
    let c = &doc.attributes[2];
    assert_eq!(c.name_range.start.line, 5);
    assert_eq!(
        slice(source, c.range.start.offset, c.range.end.offset),
        "c = \"é\""
    );
    assert_eq!(c.expression_range.end.byte as usize, source.len() - 1);
}

#[test]
fn a_source_over_the_limit_is_an_error_before_it_is_parsed() {
    use arkwarden_hcl_parser::MAX_SOURCE_BYTES;
    // A comment of exactly the limit is fine.
    let at_limit = format!("#{}\n", "x".repeat(MAX_SOURCE_BYTES - 2));
    assert_eq!(at_limit.len(), MAX_SOURCE_BYTES);
    assert!(parse(&at_limit).is_ok());
    let over = format!("#{}\n", "x".repeat(MAX_SOURCE_BYTES - 1));
    let err = parse(&over).unwrap_err();
    assert_eq!((err.line, err.column), (1, 1));
    assert!(err.message.contains("over the limit"), "{err}");
    assert!(err.message.contains(&MAX_SOURCE_BYTES.to_string()), "{err}");
    // Bytes count, not characters: a file of 3-byte characters is over at a third.
    let wide = "日".repeat(MAX_SOURCE_BYTES / 3 + 1);
    assert!(parse(&format!("#{wide}\n")).is_err());
}

#[test]
fn a_keyword_run_into_the_next_word_is_reported_where_it_is() {
    let err = arkwarden_hcl_parser::parse("a = [\n  for k invar.l : 1\n]\n").unwrap_err();
    assert_eq!(
        (err.line, err.column, err.message.as_str()),
        (2, 9, "expected the keyword `in`: put a space after it")
    );
    assert!(arkwarden_hcl_parser::parse_expression("[for k in var.l : k ifk]").is_err());
}

/// `levels` of nesting, each an operand after two binary operators, around an operand
/// that cannot be read.
fn nested_after_operators(open: &str, close: &str, levels: usize) -> String {
    format!(
        "a = {}1+1+<{}\n",
        format!("1+1+{open}").repeat(levels),
        close.repeat(levels)
    )
}

#[test]
fn nesting_after_operators_fails_quickly() {
    let start = std::time::Instant::now();
    for (open, close) in [("\"${", "}\""), ("(", ")")] {
        for levels in [22, 40, 60] {
            let source = nested_after_operators(open, close, levels);
            let error = parse(&source).unwrap_err();
            assert!(error.message.contains("too much nesting"), "{error}");
            assert!(parse_expression(source[4..].trim_end()).is_err());
        }
    }
    // A repeated key brings a second pass with one more operator before each key.
    let keys = format!(
        "a = {}1+<{}\nb = {{ k = 1, k = 2 }}\n",
        "{ 1+".repeat(40),
        " = 1 }".repeat(40)
    );
    assert!(parse(&keys).is_err());
    // A large object is searched key by key each time it is read again.
    let distinct: String = (0..10_000).map(|n| format!("k{n}=1,")).collect();
    for items in [distinct, "a=1,".repeat(10_000)] {
        for levels in [4, 5] {
            let source = format!(
                "a = {}{{{items}}}+1+<{}\n",
                "1+1+(".repeat(levels),
                ")".repeat(levels)
            );
            let error = parse(&source).unwrap_err();
            assert!(error.message.starts_with("too many object keys"), "{error}");
        }
    }
    assert!(start.elapsed() < std::time::Duration::from_secs(1));
}

#[test]
fn ordinary_operators_and_nesting_are_read() {
    let line = "a_N = var.a && !var.b && (var.c > 1 || length([for x in var.l : x - 1]) >= 0) \
                ? \"${var.d}-${var.e}\" : core::max(1, 2, -3)\n";
    let source: String = (0..2000)
        .map(|n| line.replace("a_N", &format!("a_{n}")))
        .collect();
    assert_eq!(parse(&source).unwrap().attributes.len(), 2000);
}

#[test]
fn too_many_object_keys_are_refused_quickly() {
    let distinct: String = (0..40_000).map(|n| format!("k{n}=1\n")).collect();
    let repeated = "a=1\n".repeat(40_000);
    let spread = "a={k=1}\n";
    let start = std::time::Instant::now();
    for keys in [distinct, repeated] {
        let error = parse(&format!("a={{\n{keys}}}\n")).unwrap_err();
        assert_eq!(error.message, "more than 10000 object keys");
        assert_eq!((error.line, error.column), (10_002, 1));
    }
    assert!(start.elapsed() < std::time::Duration::from_secs(1));
    let many: String = (0..10_001)
        .map(|n| spread.replace('a', &format!("a{n}")))
        .collect();
    assert!(parse(&many).is_err());
    let allowed: String = (0..10_000).map(|n| format!("k{n}=1\n")).collect();
    assert!(parse(&format!("a={{\n{allowed}}}\n")).is_ok());
}

const TOO_COSTLY_KEYS: &str =
    "too many long or complex keys in one object to parse in reasonable time";

/// `hcl-edit` compares keys that are expressions part by part, so fewer are allowed.
#[test]
fn many_keys_that_are_expressions_are_refused_quickly() {
    let zeros = "0,".repeat(40);
    let ones = "1-".repeat(40);
    let shapes: [&dyn Fn(u32) -> String; 6] = [
        &|n| format!("{ones}{n}=1,"),
        &|n| format!("([{zeros}{n}])=1,"),
        &|n| format!("(a[{n}])=1,"),
        &|n| format!("a.b.c.d.e[{n}]: 1,"),
        &|n| format!("\"name-${{var.x}}-{n}\" = 1\n"),
        &|n| format!("x ? y : z{n} = 1\n"),
    ];
    let start = std::time::Instant::now();
    for shape in shapes {
        let items: String = (0..9_999).map(shape).collect();
        let error = parse(&format!("a={{\n{items}}}\n")).unwrap_err();
        assert_eq!(error.message, TOO_COSTLY_KEYS);
    }
    let long = "p".repeat(100);
    let items: String = (0..9_000).map(|n| format!("\"{long}{n}\"=1,")).collect();
    let error = parse(&format!("a={{{items}}}\n")).unwrap_err();
    assert_eq!(error.message, TOO_COSTLY_KEYS);
    assert!(start.elapsed() < std::time::Duration::from_secs(5));
}

#[test]
fn ordinary_keys_that_are_expressions_are_read() {
    let one: String = (0..400).map(|n| format!("(var.k[{n}]) = 1\n")).collect();
    assert!(parse(&format!("a = {{\n{one}}}\n")).is_ok());
    let many: String = (0..2_000)
        .map(|n| format!("a{n} = {{ (var.k) = 1, \"${{var.p}}-b\": 2, \"c.d\" = 3 }}\n"))
        .collect();
    assert!(parse(&many).is_ok());
    let plain: String = (0..9_999).map(|n| format!("\"a.b/{n}\" = 1\n")).collect();
    assert!(parse(&format!("a = {{\n{plain}}}\n")).is_ok());
}

/// `hcl-edit` reads a directive's text past the closing quote or the end marker,
/// which would hide what follows from the checks.
#[test]
fn a_directive_cannot_run_past_the_end_of_its_template() {
    for source in [
        "a = \"%{ if x }\" /* ${y} */ %{ endif }\"\n",
        "a = <<E\n%{ if x }\nE\n%{ endif }\nE\n",
        "a = \"%{ if x }\\${y}%{ endif }\"\n",
        "a = \"%{ if x }\\q%{ endif }\"\n",
    ] {
        assert!(parse(source).is_err(), "{source:?}");
    }
    assert!(parse("a = \"%{~ /* c */ for x in y ~}\\\"${x}\\\\%{ endfor }\"\n").is_ok());
}
