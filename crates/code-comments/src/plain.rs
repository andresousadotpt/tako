use crate::comment::Comment;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Anywhere,
    StartOfWord,
    StartOfLine,
}

#[derive(Clone, Copy)]
struct Syntax {
    line: Option<(&'static str, Place)>,
    block: Option<(&'static str, &'static str)>,
    quotes: &'static [char],
    backslash_escapes: bool,
}

const JSON: Syntax = Syntax {
    line: Some(("//", Place::Anywhere)),
    block: Some(("/*", "*/")),
    quotes: &['"'],
    backslash_escapes: true,
};

const CSS: Syntax = Syntax {
    line: None,
    block: Some(("/*", "*/")),
    quotes: &['\'', '"'],
    backslash_escapes: true,
};

const XML: Syntax = Syntax {
    line: None,
    block: Some(("<!--", "-->")),
    quotes: &[],
    backslash_escapes: false,
};

const SQL: Syntax = Syntax {
    line: Some(("--", Place::Anywhere)),
    block: Some(("/*", "*/")),
    quotes: &['\'', '"', '`'],
    backslash_escapes: false,
};

const TREE_SITTER_QUERY: Syntax = Syntax {
    line: Some((";", Place::Anywhere)),
    block: None,
    quotes: &['"'],
    backslash_escapes: true,
};

const MAKE_RULE: Syntax = Syntax {
    line: Some(("#", Place::Anywhere)),
    block: None,
    quotes: &[],
    backslash_escapes: true,
};

const MAKE_RECIPE: Syntax = Syntax {
    line: Some(("#", Place::StartOfWord)),
    block: None,
    quotes: &['\'', '"'],
    backslash_escapes: true,
};

const GIT_IGNORE: Syntax = Syntax {
    line: Some(("#", Place::StartOfLine)),
    block: None,
    quotes: &[],
    backslash_escapes: false,
};

const CODE_OWNERS: Syntax = Syntax {
    line: Some(("#", Place::StartOfWord)),
    block: None,
    quotes: &[],
    backslash_escapes: true,
};

pub fn json(source: &str) -> Vec<Comment> {
    scan(source, JSON)
}

pub fn css(source: &str) -> Vec<Comment> {
    scan(source, CSS)
}

pub fn xml(source: &str) -> Vec<Comment> {
    scan(source, XML)
}

pub fn sql(source: &str) -> Vec<Comment> {
    scan(source, SQL)
}

pub fn tree_sitter_query(source: &str) -> Vec<Comment> {
    scan(source, TREE_SITTER_QUERY)
}

pub fn git_ignore(source: &str) -> Vec<Comment> {
    scan(source, GIT_IGNORE)
}

pub fn code_owners(source: &str) -> Vec<Comment> {
    scan(source, CODE_OWNERS)
}

pub fn makefile(source: &str) -> Vec<Comment> {
    let mut comments = Vec::new();
    let mut line_start = 0;
    for line in source.split_inclusive('\n') {
        let syntax = if line.starts_with('\t') {
            MAKE_RECIPE
        } else {
            MAKE_RULE
        };
        comments.extend(
            scan(line, syntax)
                .into_iter()
                .map(|comment| comment.moved_by(line_start)),
        );
        line_start += line.len();
    }
    comments
}

fn scan(source: &str, syntax: Syntax) -> Vec<Comment> {
    let mut comments = Vec::new();
    let mut open_quote = None;
    let mut before = '\n';
    let mut at = 0;
    while let Some(here) = source[at..].chars().next() {
        if here == '\\' && syntax.backslash_escapes {
            at += here.len_utf8() + source[at + 1..].chars().next().map_or(0, char::len_utf8);
            before = here;
            continue;
        }
        if let Some(quote) = open_quote {
            if here == quote {
                open_quote = None;
            }
        } else if let Some(length) = comment_length(&source[at..], before, syntax) {
            comments.push(Comment::at(source, at..at + length));
            at += length;
            before = ' ';
            continue;
        } else if syntax.quotes.contains(&here) {
            open_quote = Some(here);
        }
        before = here;
        at += here.len_utf8();
    }
    comments
}

fn comment_length(rest: &str, before: char, syntax: Syntax) -> Option<usize> {
    if let Some((marker, place)) = syntax.line
        && rest.starts_with(marker)
        && fits(place, before)
    {
        return Some(rest.find('\n').unwrap_or(rest.len()));
    }
    let (open, close) = syntax.block?;
    let inside = rest.strip_prefix(open)?;
    let end = inside.find(close).map(|end| open.len() + end + close.len());
    Some(end.unwrap_or(rest.len()))
}

fn fits(place: Place, before: char) -> bool {
    match place {
        Place::Anywhere => true,
        Place::StartOfWord => {
            before.is_whitespace() || matches!(before, ';' | '&' | '|' | '(' | '@')
        }
        Place::StartOfLine => before == '\n',
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(comments: Vec<Comment>) -> Vec<String> {
        comments.into_iter().map(|comment| comment.text).collect()
    }

    #[test]
    fn json_comments_are_found_outside_strings() {
        let source =
            "{\n  // one\n  \"url\": \"https://a.b/*\", /* two */\n  \"q\": \"\\\" // no\"\n}";
        assert_eq!(texts(json(source)), ["// one", "/* two */"]);
    }

    #[test]
    fn css_comments_are_found_outside_strings() {
        let source = "/* one */\na::before { content: \"/* no */\\\"\"; background: url(https://a.b//c); } /* two\n*/";
        assert_eq!(texts(css(source)), ["/* one */", "/* two\n*/"]);
    }

    #[test]
    fn xml_comments_can_take_many_lines() {
        let source = "<a>\n<!-- one\ntwo -->\n<b href=\"https://a.b/#c\"/></a>";
        assert_eq!(texts(xml(source)), ["<!-- one\ntwo -->"]);
    }

    #[test]
    fn sql_comments_are_found_outside_strings() {
        let source = "SELECT '-- no', 'it''s /* no */'; -- one\n/* two */ SELECT a - b;";
        assert_eq!(texts(sql(source)), ["-- one", "/* two */"]);
    }

    #[test]
    fn query_comments_are_found_outside_strings() {
        let source = "; one\n\";\" @punctuation ; two\n\"\\\";\" @a";
        assert_eq!(texts(tree_sitter_query(source)), ["; one", "; two"]);
    }

    #[test]
    fn a_makefile_has_comments_in_rules_and_in_recipes() {
        let source =
            "A := b # one\nB := \\#c\nall:\n\t# two\n\t@# three\n\techo '# no' $$# a#b # four\n";
        let found = makefile(source);
        assert_eq!(found[1].line_in(source), 4);
        assert_eq!(texts(found), ["# one", "# two", "# three", "# four"]);
    }

    #[test]
    fn git_ignore_reads_a_hash_only_at_the_start_of_a_line() {
        assert_eq!(texts(git_ignore("# one\na#b\nc #d\n\\#e\n")), ["# one"]);
    }

    #[test]
    fn code_owners_can_end_a_line_with_a_comment() {
        let source = "# one\n/docs/ @someone # two\n/a#b @someone\n";
        assert_eq!(texts(code_owners(source)), ["# one", "# two"]);
    }

    #[test]
    fn an_open_block_goes_to_the_end() {
        assert_eq!(texts(sql("a /* é")), ["/* é"]);
    }

    #[test]
    fn a_backslash_can_be_the_last_character() {
        assert!(json("\"é\\").is_empty());
    }
}
