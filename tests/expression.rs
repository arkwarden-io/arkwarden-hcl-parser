// SPDX-License-Identifier: Apache-2.0

use arkwarden_hcl_parser::{MAX_EXPRESSION_DEPTH, parse, parse_expression};
use serde_json::{Value, json};

/// The tree as JSON, with each range replaced by the text it covers.
fn tree(source: &str) -> Value {
    let expr = parse_expression(source).unwrap_or_else(|e| panic!("{source:?}: {e}"));
    let mut value = serde_json::to_value(expr).unwrap();
    text(&mut value, &source.encode_utf16().collect::<Vec<_>>());
    value
}

fn text(value: &mut Value, source: &[u16]) {
    match value {
        Value::Object(map) => {
            if let Some(range) = map.remove("range") {
                let at =
                    |end: &str| usize::try_from(range[end]["offset"].as_u64().unwrap()).unwrap();
                let slice = String::from_utf16(&source[at("start")..at("end")]).unwrap();
                map.insert("text".into(), slice.into());
            }
            map.values_mut().for_each(|v| text(v, source));
        }
        Value::Array(list) => list.iter_mut().for_each(|v| text(v, source)),
        _ => {}
    }
}

#[test]
fn objects_and_tuples_give_each_key_and_value_with_its_source() {
    let got = tree("{\n  é = \"ü\", \"q k\": [1, true, null] # c\n  (var.k) = {}\n}");
    let items = got["items"].as_array().unwrap();
    assert_eq!(got["type"], "object");
    assert_eq!(
        items[0]["key"],
        json!({"type": "string", "value": "é", "text": "é"})
    );
    assert_eq!(
        items[0]["value"],
        json!({"type": "string", "value": "ü", "text": "\"ü\""})
    );
    assert_eq!(items[0]["text"], "é = \"ü\"");
    assert_eq!(items[1]["key"]["value"], "q k");
    assert_eq!(items[1]["value"]["text"], "[1, true, null]");
    assert_eq!(items[1]["value"]["items"][2]["type"], "null");
    assert_eq!(items[2]["key"]["type"], "parentheses");
    assert_eq!(items[2]["key"]["expression"]["type"], "traversal");
    assert_eq!(
        items[2]["value"],
        json!({"type": "object", "items": [], "text": "{}"})
    );
}

#[test]
fn traversals_give_their_root_and_steps() {
    let got = tree("module.a[0].b[\"k\"].*.c[*].d.1[each.key]");
    assert_eq!(
        got["root"],
        json!({"type": "variable", "name": "module", "text": "module"})
    );
    let steps = got["steps"].as_array().unwrap();
    let kinds: Vec<_> = steps
        .iter()
        .map(|s| (s["type"].as_str().unwrap(), s["text"].as_str().unwrap()))
        .collect();
    assert_eq!(
        kinds,
        [
            ("attr", ".a"),
            ("index", "[0]"),
            ("attr", ".b"),
            ("index", "[\"k\"]"),
            ("splat", ".*"),
            ("attr", ".c"),
            ("splat", "[*]"),
            ("attr", ".d"),
            ("index", ".1"),
            ("index", "[each.key]"),
        ]
    );
    assert_eq!(
        steps[1]["key"],
        json!({"type": "number", "value": 0.0, "text": "0"})
    );
    assert_eq!(steps[3]["key"]["value"], "k");
    assert_eq!(
        steps[8]["key"],
        json!({"type": "number", "value": 1.0, "text": "1"})
    );
    assert_eq!(steps[9]["key"]["type"], "traversal");
}

#[test]
fn calls_operators_conditionals_and_for_expressions_hold_their_parts() {
    let got = tree("provider::aws::arn_parse(local.list...)");
    assert_eq!(got["name"], "provider::aws::arn_parse");
    assert_eq!(got["expand_final"], true);
    assert_eq!(got["args"][0]["text"], "local.list");

    let got = tree("!a ? (b + c * -d) : 2");
    assert_eq!(got["condition"]["operator"], "!");
    let sum = &got["true_result"]["expression"];
    assert_eq!(
        (&sum["operator"], &sum["text"]),
        (&json!("+"), &json!("b + c * -d"))
    );
    assert_eq!(sum["right"]["text"], "c * -d");
    assert_eq!(got["false_result"]["value"], 2.0);

    let got = tree("{for k, v in var.m : upper(k) => v... if v != null}");
    assert_eq!(
        (&got["key_var"], &got["value_var"]),
        (&json!("k"), &json!("v"))
    );
    assert_eq!(got["collection"]["text"], "var.m");
    assert_eq!(got["key"]["name"], "upper");
    assert_eq!(got["grouping"], true);
    assert_eq!(got["condition"]["text"], "v != null");
}

#[test]
fn templates_give_their_parts() {
    let got = tree(r#""a\t$${x}-${var.p}%{ if local.q }y%{ else }${z}%{ endif }""#);
    assert_eq!(
        (&got["type"], &got["heredoc"]),
        (&json!("template"), &json!(false))
    );
    let parts = got["parts"].as_array().unwrap();
    assert_eq!(parts[0]["value"], "a\t${x}-");
    assert_eq!(parts[1]["text"], "${var.p}");
    assert_eq!(parts[1]["expression"]["text"], "var.p");
    assert_eq!(parts[2]["condition"]["text"], "local.q");
    assert_eq!(parts[2]["then"][0]["value"], "y");
    assert_eq!(parts[2]["else"][0]["expression"]["name"], "z");

    // A heredoc's text is as written, whether or not a line break follows its marker.
    for source in [
        "<<-EOT\n  a ${b.c}\n   %{ for x in var.l }${x}%{ endfor }\n  EOT",
        "<<EOT\nq\n EOT_\nEOT\n",
    ] {
        let got = tree(source);
        assert_eq!(got["heredoc"], true);
        for part in got["parts"].as_array().unwrap() {
            if part["type"] == "literal" {
                assert_eq!(part["value"], part["text"]);
            }
        }
    }
    assert_eq!(tree("<<EOT\n EOT_\nEOT")["parts"][0]["value"], " EOT_\n");
    assert_eq!(tree("<<EOT\nEOT")["parts"], json!([]));
}

#[test]
fn every_attribute_parse_accepts_has_a_structure() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/valid");
    for entry in std::fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        let source = std::fs::read_to_string(&path).unwrap();
        let doc = parse(&source).unwrap();
        let mut blocks: Vec<_> = doc.blocks.iter().collect();
        let mut attributes: Vec<_> = doc.attributes.iter().collect();
        while let Some(block) = blocks.pop() {
            attributes.extend(&block.attributes);
            blocks.extend(&block.blocks);
        }
        for attribute in attributes {
            tree(&attribute.expression);
        }
    }
}

#[test]
fn fails_closed_with_a_location() {
    for (source, line, column) in [
        ("", 1, 1),
        ("a =", 1, 3),
        ("1\nb = 2", 2, 1),
        ("\"a\nb\"", 1, 3),
        ("[1,\n  }", 2, 3),
    ] {
        let err = parse_expression(source).expect_err(source);
        assert_eq!((err.line, err.column), (line, column), "{source:?}: {err}");
    }
    assert!(parse_expression("1\n}").is_err());
    assert!(parse_expression("1\nb {}").is_err());
    let big = "1".repeat(arkwarden_hcl_parser::MAX_SOURCE_BYTES + 1);
    assert!(
        parse_expression(&big)
            .unwrap_err()
            .message
            .contains("over the limit")
    );
}

#[test]
fn refuses_a_tree_deeper_than_the_limit() {
    let chain = |operators: usize| "a".to_owned() + &"+a".repeat(operators);
    assert!(parse_expression(&chain(MAX_EXPRESSION_DEPTH - 1)).is_ok());
    let err = parse_expression(&chain(MAX_EXPRESSION_DEPTH)).unwrap_err();
    assert!(err.message.contains("more than 128 deep"), "{err}");
    let nested = "[".repeat(200) + &"]".repeat(200);
    assert!(parse_expression(&nested).is_err());
}

#[test]
fn a_repeated_object_key_is_listed_each_time() {
    let got = tree(
        "{ a = 1, a = 2, \"a\" = 3, -x = 4, -x = 5, b == c ? d : e = 6, t.u + 1 = 7, f(a) = 8 }",
    );
    let items = got["items"].as_array().unwrap();
    let keys: Vec<_> = items
        .iter()
        .map(|i| i["key"]["text"].as_str().unwrap())
        .collect();
    assert_eq!(
        keys,
        [
            "a",
            "a",
            "\"a\"",
            "-x",
            "-x",
            "b == c ? d : e",
            "t.u + 1",
            "f(a)"
        ]
    );
    // Each key reads as it does in an object that repeats none.
    for item in items {
        let alone = tree(&format!(
            "{{ {} = 0 }}",
            item["key"]["text"].as_str().unwrap()
        ));
        assert_eq!(item["key"], alone["items"][0]["key"]);
    }
    let values: Vec<_> = items
        .iter()
        .map(|i| i["value"]["value"].as_f64().unwrap())
        .collect();
    assert_eq!(values, [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]);
}

#[test]
fn an_error_after_a_repeated_key_is_located_in_the_source() {
    let err = parse("a = { k = 1, k = 2 }\nb = {\n  k = 1, k = @ }\n").unwrap_err();
    assert_eq!((err.line, err.column), (3, 14), "{err}");
    // A repeated attribute is still an error, as in Terraform.
    assert!(parse("a = 1\na = 2\n").is_err());
}

#[test]
fn a_repeated_object_key_is_found_across_crlf_line_breaks() {
    let source = "a = { k = 1, k = 2 }\r\nb \"c\" { d = {\r\n  k = 1\r\n  k = 2\r\n} }\r\n";
    assert_eq!(parse(source).unwrap().blocks.len(), 1);
}

#[test]
fn escapes_in_directive_bodies_are_decoded() {
    for source in [
        r#""%{ if true }\u0070ublic-read%{ endif }""#,
        r#""%{ if false }x%{ else }\U00000070ublic-read%{ endif }""#,
        r#""%{ for x in [1] }\u0070ublic-read%{ endfor }""#,
    ] {
        let tree = format!("{:?}", parse_expression(source).unwrap());
        assert!(tree.contains(r#"value: "public-read""#), "{tree}");
        assert!(!tree.contains(r"\\"), "{tree}");
    }
    let tree = format!(
        "{:?}",
        parse_expression(r#""%{ if true }\\u0070\n%{ endif }""#).unwrap()
    );
    assert!(tree.contains(r#"value: "\\u0070\n""#), "{tree}");
    assert!(parse_expression(r#""%{ if true }\q%{ endif }""#).is_err());
}
