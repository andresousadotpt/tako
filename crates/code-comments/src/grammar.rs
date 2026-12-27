use std::ops::Range;

use tree_sitter::{Language, Node, Parser, Tree};

use crate::comment::Comment;
use crate::plain;

const HTML_COMMENT_START: &str = "<!--";

pub fn rust(source: &str) -> Result<Vec<Comment>, String> {
    let tree = parse(tree_sitter_rust::LANGUAGE, source)?;
    let mut comments = Vec::new();
    for_each_node(&tree, |node| {
        let is_comment = matches!(node.kind(), "line_comment" | "block_comment")
            || is_doc_attribute(node, source);
        if is_comment {
            comments.push(Comment::at(source, node.byte_range()));
        }
        !is_comment
    });
    Ok(comments)
}

fn is_doc_attribute(node: Node, source: &str) -> bool {
    let is_doc = |name: Node| &source[name.byte_range()] == "doc";
    node.kind() == "attribute"
        && node.named_child(0).is_some_and(is_doc)
        && node.child_by_field_name("value").is_some()
}

pub fn shell(source: &str) -> Result<Vec<Comment>, String> {
    let tree = parse(tree_sitter_bash::LANGUAGE, source)?;
    let mut comments = node_comments(&tree, source);
    comments.retain(|comment| !is_shebang(comment));
    Ok(comments)
}

fn is_shebang(comment: &Comment) -> bool {
    comment.start == 0 && comment.text.starts_with("#!")
}

pub fn toml(source: &str) -> Result<Vec<Comment>, String> {
    let tree = parse(tree_sitter_toml_ng::LANGUAGE, source)?;
    Ok(node_comments(&tree, source))
}

pub fn yaml(source: &str) -> Result<Vec<Comment>, String> {
    let tree = parse(tree_sitter_yaml::LANGUAGE, source)?;
    let mut comments = node_comments(&tree, source);
    for script in scripts(&tree, source) {
        let tree = parse_part(tree_sitter_bash::LANGUAGE, source, script)?;
        comments.extend(node_comments(&tree, source));
    }
    comments.sort_by_key(|comment| comment.start);
    Ok(comments)
}

pub fn typescript(source: &str) -> Result<Vec<Comment>, String> {
    typescript_part(source, 0..source.len())
}

pub fn typescript_part(source: &str, part: Range<usize>) -> Result<Vec<Comment>, String> {
    script_comments(tree_sitter_typescript::LANGUAGE_TYPESCRIPT, source, part)
}

pub fn javascript(source: &str) -> Result<Vec<Comment>, String> {
    script_comments(tree_sitter_javascript::LANGUAGE, source, 0..source.len())
}

fn script_comments(
    language: impl Into<Language>,
    source: &str,
    part: Range<usize>,
) -> Result<Vec<Comment>, String> {
    let tree = without_errors(parse_part(language, source, part)?)?;
    Ok(node_comments(&tree, source))
}

fn scripts(tree: &Tree, source: &str) -> Vec<Range<usize>> {
    let mut scripts = Vec::new();
    for_each_node(tree, |node| {
        if node.kind() == "block_scalar" && key_of(node, source) == Some("run") {
            let block = node.byte_range();
            let header = source[block.clone()].find('\n').unwrap_or(block.len());
            scripts.push(block.start + header..block.end);
        }
        true
    });
    scripts
}

fn key_of<'source>(value: Node, source: &'source str) -> Option<&'source str> {
    let pair = value.parent()?.parent()?;
    Some(&source[pair.child_by_field_name("key")?.byte_range()])
}

fn node_comments(tree: &Tree, source: &str) -> Vec<Comment> {
    ranges_of(tree, "comment")
        .into_iter()
        .map(|range| Comment::at(source, range))
        .collect()
}

pub fn markdown(source: &str) -> Result<Vec<Comment>, String> {
    let tree = parse(tree_sitter_md::LANGUAGE, source)?;
    let mut html = ranges_of(&tree, "html_block");
    for text in ranges_of(&tree, "inline") {
        if source[text.clone()].contains(HTML_COMMENT_START) {
            let tree = parse_part(tree_sitter_md::INLINE_LANGUAGE, source, text)?;
            html.extend(ranges_of(&tree, "html_tag"));
        }
    }
    html.sort_by_key(|part| part.start);
    Ok(html
        .into_iter()
        .flat_map(|part| html_comments(source, part))
        .collect())
}

fn ranges_of(tree: &Tree, kind: &str) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    for_each_node(tree, |node| {
        if node.kind() == kind {
            ranges.push(node.byte_range());
        }
        true
    });
    ranges
}

fn html_comments(source: &str, part: Range<usize>) -> impl Iterator<Item = Comment> {
    let start = part.start;
    plain::xml(&source[part])
        .into_iter()
        .map(move |comment| comment.moved_by(start))
}

fn parse(language: impl Into<Language>, source: &str) -> Result<Tree, String> {
    without_errors(parse_part(language, source, 0..source.len())?)
}

fn without_errors(tree: Tree) -> Result<Tree, String> {
    match first_error(&tree) {
        Some(line) => Err(cant_read(line)),
        None => Ok(tree),
    }
}

pub fn cant_read(line: usize) -> String {
    format!("the check can't read line {line}")
}

fn first_error(tree: &Tree) -> Option<usize> {
    let mut line = None;
    if tree.root_node().has_error() {
        for_each_node(tree, |node| {
            if line.is_none() && (node.is_error() || node.is_missing()) {
                line = Some(node.start_position().row + 1);
            }
            line.is_none()
        });
    }
    line
}

fn parse_part(
    language: impl Into<Language>,
    source: &str,
    part: Range<usize>,
) -> Result<Tree, String> {
    let mut parser = Parser::new();
    parser
        .set_language(&language.into())
        .map_err(|error| error.to_string())?;
    parser
        .set_included_ranges(&[range_with_points(source, part)])
        .map_err(|error| error.to_string())?;
    parser
        .parse(source, None)
        .ok_or_else(|| "the parser stopped".to_string())
}

fn range_with_points(source: &str, part: Range<usize>) -> tree_sitter::Range {
    tree_sitter::Range {
        start_byte: part.start,
        end_byte: part.end,
        start_point: point_at(source, part.start),
        end_point: point_at(source, part.end),
    }
}

fn point_at(source: &str, byte: usize) -> tree_sitter::Point {
    let before = &source[..byte];
    let line_start = before.rfind('\n').map_or(0, |newline| newline + 1);
    tree_sitter::Point {
        row: before.matches('\n').count(),
        column: byte - line_start,
    }
}

fn for_each_node<'tree>(tree: &'tree Tree, mut visit_children: impl FnMut(Node<'tree>) -> bool) {
    let mut cursor = tree.walk();
    loop {
        if visit_children(cursor.node()) && cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(comments: Result<Vec<Comment>, String>) -> Vec<String> {
        let comments = comments.expect("the source must parse");
        comments.into_iter().map(|comment| comment.text).collect()
    }

    #[test]
    fn rust_comments_of_every_form_are_found() {
        let source = "//! one\n/// two\nfn a() {\n    b(); // three\n    /* four /* deep */ */\n}\n/** five */\nstruct C;\n";
        assert_eq!(
            texts(rust(source)),
            [
                "//! one",
                "/// two",
                "// three",
                "/* four /* deep */ */",
                "/** five */"
            ]
        );
    }

    #[test]
    fn rust_comments_inside_macros_are_found() {
        let source = "fn a() {\n    json!({ \"a\": 1, // one\n    });\n}\nmacro_rules! b { () => { /* two */ } }\n";
        assert_eq!(texts(rust(source)), ["// one", "/* two */"]);
    }

    #[test]
    fn a_doc_attribute_with_text_is_a_comment() {
        let source = "#![doc = \"one\"]\n#[doc(hidden)]\nfn a() {}\n#[doc = \"two\"]\nfn b() {}\n";
        assert_eq!(texts(rust(source)), ["doc = \"one\"", "doc = \"two\""]);
    }

    #[test]
    fn rust_strings_and_characters_are_not_comments() {
        let source = r####"
const URL: &str = "https://example.com//a";
const GLOB: &str = "src/**/*.rs";
const ESCAPED: &str = "\" // no";
const RAW: &str = r#"// no "quoted" /* no */"#;
const DEEP: &str = r###"/// no "## "###;
const BYTES: &[u8] = b"//";
const RAW_BYTES: &[u8] = br"/*";
const C_TEXT: &core::ffi::CStr = c"// no";
const SLASH: [char; 2] = ['/', '/'];
const QUOTE: char = '"';
const DIVIDED: u32 = 8 / 2 / 2;
fn a<'a>(b: &'a str) -> String { format!("//{b}/*") }
"####;
        assert_eq!(texts(rust(source)), Vec::<String>::new());
    }

    #[test]
    fn a_shebang_is_allowed_only_on_the_first_line() {
        let source = "#!/usr/bin/env bash\necho a\n#!/bin/sh\n";
        assert_eq!(texts(shell(source)), ["#!/bin/sh"]);
    }

    #[test]
    fn shell_comments_are_found_outside_words_and_strings() {
        let source = "a=${b#c} # one\necho \"# no\" '# no' $# ${#a} https://a.b/#c\n# shellcheck disable=SC2086\ncat <<EOF\n# no\nEOF\n";
        assert_eq!(
            texts(shell(source)),
            ["# one", "# shellcheck disable=SC2086"]
        );
    }

    #[test]
    fn toml_comments_are_found_outside_strings() {
        let source = "# one\na = \"# no\" # two\nb = '''\n# no\n'''\nc = [\n    1, # three\n]\n";
        assert_eq!(texts(toml(source)), ["# one", "# two", "# three"]);
    }

    #[test]
    fn yaml_comments_are_found_outside_strings() {
        let source = "# one\na: b#c # two\nd: \"# no\"\ne: |\n    # no\nf: https://a.b/#c\n";
        assert_eq!(texts(yaml(source)), ["# one", "# two"]);
    }

    #[test]
    fn a_workflow_script_is_read_as_shell() {
        let source = "steps:\n    - uses: a/b@v1 # one\n    - run: |\n          # two\n          echo \"# no ${{ github.sha }}\" # three\n    - name: last # four\n";
        let found = yaml(source).unwrap();
        let lines: Vec<usize> = found
            .iter()
            .map(|comment| comment.line_in(source))
            .collect();
        assert_eq!(lines, [2, 4, 5, 6]);
        assert_eq!(texts(Ok(found)), ["# one", "# two", "# three", "# four"]);
    }

    #[test]
    fn typescript_comments_are_found_outside_strings() {
        let source = r#"// one
import a from "https://a.b//c";
/** two */
export const b = `https://${a /* three */}/* no */`;
const c = /\/\/ no [/*]/g;
const d = <T,>(e: T): T => e; // @ts-expect-error
const f = 8 / 2 / 2;
"#;
        assert_eq!(
            texts(typescript(source)),
            ["// one", "/** two */", "/* three */", "// @ts-expect-error"]
        );
    }

    #[test]
    fn javascript_comments_are_found_outside_strings() {
        let source = "export default { url: 'https://a.b', glob: \"src/**/*.js\" }; // one\n";
        assert_eq!(texts(javascript(source)), ["// one"]);
    }

    #[test]
    fn markdown_comments_are_found_outside_code() {
        let source = "# Title\n\n<!-- one -->\n\nText <!-- two --> and `<!-- no -->`.\n\n```html\n<!-- no -->\n```\n\n- item\n\n    <!-- three -->\n";
        assert_eq!(
            texts(markdown(source)),
            ["<!-- one -->", "<!-- two -->", "<!-- three -->"]
        );
    }

    #[test]
    fn a_file_with_a_syntax_error_is_not_skipped() {
        assert_eq!(
            rust("fn a() {}\nfn (\n"),
            Err("the check can't read line 2".to_string())
        );
    }
}
