fn assert_parse(grammar: tree_sitter::Language, text: &str, expected: &str) {
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&grammar).unwrap();
    let tree = parser.parse(text, None).unwrap();
    assert_eq!(tree.root_node().kind(), expected);
    assert!(!tree.root_node().has_error());
    assert_eq!(tree.root_node().end_byte(), text.len());
}

#[test]
fn json_unicode() {
    assert_parse(
        tree_sitter_json::LANGUAGE.into(),
        r#"{"city":"İzmir","icon":"🦀"}"#,
        "document",
    );
}

#[test]
fn rust_unicode() {
    assert_parse(
        tree_sitter_rust::LANGUAGE.into(),
        r#"fn main() { let city = "İzmir"; }"#,
        "source_file",
    );
}
