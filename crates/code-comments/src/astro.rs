use std::ops::Range;

use crate::comment::Comment;
use crate::{grammar, plain};

const FENCE: &str = "---";
const VOID_ELEMENTS: [&str; 14] = [
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

pub fn comments(source: &str) -> Result<Vec<Comment>, String> {
    let mut reader = Reader {
        source,
        at: 0,
        comments: Vec::new(),
    };
    reader.frontmatter()?;
    reader.children()?;
    if reader.at < source.len() {
        return Err(reader.cant_read(reader.at));
    }
    Ok(reader.comments)
}

struct Reader<'source> {
    source: &'source str,
    at: usize,
    comments: Vec<Comment>,
}

impl<'source> Reader<'source> {
    fn frontmatter(&mut self) -> Result<(), String> {
        let blank = self.source.len() - self.source.trim_start().len();
        if !self.source[blank..].starts_with(FENCE) {
            return Ok(());
        }
        let start = blank + FENCE.len();
        let length = self.source[start..]
            .find("\n---")
            .ok_or_else(|| self.cant_read(blank))?;
        self.typescript(start..start + length)?;
        self.at = start + length + "\n---".len();
        Ok(())
    }

    fn typescript(&mut self, part: Range<usize>) -> Result<(), String> {
        self.comments
            .extend(grammar::typescript_part(self.source, part)?);
        Ok(())
    }

    fn children(&mut self) -> Result<(), String> {
        while let Some(here) = self.here() {
            if self.sees("<!--") {
                self.comment("-->");
            } else if self.sees("</") {
                return Ok(());
            } else if self.sees_an_element() {
                self.element()?;
            } else if here == '{' {
                self.expression()?;
            } else {
                self.at += here.len_utf8();
            }
        }
        Ok(())
    }

    fn sees_an_element(&self) -> bool {
        self.rest().strip_prefix('<').is_some_and(|name| {
            name.starts_with(|first: char| first.is_ascii_alphabetic() || first == '>')
        })
    }

    fn element(&mut self) -> Result<(), String> {
        let start = self.at;
        let (name, closes_itself) = self.opening_tag()?;
        if closes_itself || VOID_ELEMENTS.contains(&name) {
            return Ok(());
        }
        let closing_tag = format!("</{name}");
        match name {
            "style" => {
                let part = self.text_before(&closing_tag, start)?;
                let styles = plain::css(&self.source[part.clone()]);
                self.comments.extend(
                    styles
                        .into_iter()
                        .map(|comment| comment.moved_by(part.start)),
                );
            }
            "script" => {
                let part = self.text_before(&closing_tag, start)?;
                self.typescript(part)?;
            }
            _ => self.children()?,
        }
        if !self.sees(&closing_tag) {
            return Err(self.cant_read(start));
        }
        self.at += closing_tag.len();
        self.skip_past(">", start)
    }

    fn text_before(&mut self, end: &str, start: usize) -> Result<Range<usize>, String> {
        let from = self.at;
        let length = self.rest().find(end).ok_or_else(|| self.cant_read(start))?;
        self.at += length;
        Ok(from..self.at)
    }

    fn opening_tag(&mut self) -> Result<(&'source str, bool), String> {
        let start = self.at;
        self.at += 1;
        let name = self.name();
        while let Some(here) = self.here() {
            match here {
                '>' => {
                    self.at += 1;
                    return Ok((name, false));
                }
                '/' if self.sees("/>") => {
                    self.at += 2;
                    return Ok((name, true));
                }
                '/' if self.sees("/*") => self.comment("*/"),
                '/' if self.sees("//") && self.is_after_a_space() => self.comment("\n"),
                '"' | '\'' => {
                    self.at += 1;
                    self.skip_past(&here.to_string(), start)?;
                }
                '`' => self.template()?,
                '{' => self.expression()?,
                _ => self.at += here.len_utf8(),
            }
        }
        Err(self.cant_read(start))
    }

    fn name(&mut self) -> &'source str {
        let rest = self.rest();
        let ends_a_name =
            |letter: char| !(letter.is_alphanumeric() || matches!(letter, '.' | ':' | '-' | '_'));
        let name = &rest[..rest.find(ends_a_name).unwrap_or(rest.len())];
        self.at += name.len();
        name
    }

    fn is_after_a_space(&self) -> bool {
        self.source[..self.at].ends_with(char::is_whitespace)
    }

    fn expression(&mut self) -> Result<(), String> {
        let start = self.at;
        self.at += 1;
        let mut code = String::from("{");
        while let Some(here) = self.here() {
            let value_starts = a_value_can_follow(&code);
            match here {
                '}' => {
                    self.at += 1;
                    return Ok(());
                }
                '/' if self.sees("//") => {
                    self.comment("\n");
                    continue;
                }
                '/' if self.sees("/*") => {
                    self.comment("*/");
                    continue;
                }
                '<' if self.sees("<!--") => {
                    self.comment("-->");
                    continue;
                }
                '{' => self.expression()?,
                '"' | '\'' => self.string(here)?,
                '`' => self.template()?,
                '/' if value_starts => self.regular_expression()?,
                '<' if value_starts && self.sees_an_element() => {
                    self.element()?;
                    code.push(';');
                    continue;
                }
                _ => self.at += here.len_utf8(),
            }
            code.push(if here == '{' { '}' } else { here });
        }
        Err(self.cant_read(start))
    }

    fn string(&mut self, quote: char) -> Result<(), String> {
        let start = self.at;
        self.at += 1;
        while let Some(here) = self.here() {
            self.skip_a_letter(here);
            if here == quote {
                return Ok(());
            }
        }
        Err(self.cant_read(start))
    }

    fn template(&mut self) -> Result<(), String> {
        let start = self.at;
        self.at += 1;
        while let Some(here) = self.here() {
            if self.sees("${") {
                self.at += 1;
                self.expression()?;
                continue;
            }
            self.skip_a_letter(here);
            if here == '`' {
                return Ok(());
            }
        }
        Err(self.cant_read(start))
    }

    fn regular_expression(&mut self) -> Result<(), String> {
        let start = self.at;
        self.at += 1;
        let mut in_a_set = false;
        while let Some(here) = self.here().filter(|here| *here != '\n') {
            self.skip_a_letter(here);
            match here {
                '[' => in_a_set = true,
                ']' => in_a_set = false,
                '/' if !in_a_set => return Ok(()),
                _ => {}
            }
        }
        Err(self.cant_read(start))
    }

    fn skip_a_letter(&mut self, here: char) {
        self.at += here.len_utf8();
        if here == '\\' {
            self.at += self.here().map_or(0, char::len_utf8);
        }
    }

    fn comment(&mut self, end: &str) {
        let rest = self.rest();
        let length = rest.find(end).map_or(rest.len(), |found| found + end.len());
        self.comments
            .push(Comment::at(self.source, self.at..self.at + length));
        self.at += length;
    }

    fn skip_past(&mut self, end: &str, start: usize) -> Result<(), String> {
        let found = self.rest().find(end).ok_or_else(|| self.cant_read(start))?;
        self.at += found + end.len();
        Ok(())
    }

    fn here(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn sees(&self, text: &str) -> bool {
        self.rest().starts_with(text)
    }

    fn rest(&self) -> &'source str {
        &self.source[self.at..]
    }

    fn cant_read(&self, start: usize) -> String {
        grammar::cant_read(self.source[..start].matches('\n').count() + 1)
    }
}

fn a_value_can_follow(code: &str) -> bool {
    let code = code.trim_end();
    let last_word = code
        .rsplit(|letter: char| !(letter.is_alphanumeric() || letter == '_' || letter == '$'))
        .next();
    match last_word {
        Some("") | None => !code.ends_with([')', ']', '}', '"', '\'', '`']),
        Some(word) => matches!(word, "return" | "case" | "default" | "typeof" | "await"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(source: &str) -> Vec<String> {
        let comments = comments(source).expect("the source must parse");
        comments.into_iter().map(|comment| comment.text).collect()
    }

    #[test]
    fn each_part_of_a_component_can_hold_comments() {
        let source = "---\n// one\nconst url = 'https://a.b'; /* two */\n---\n<!-- three -->\n<p>{/* four */ url}</p>\n<style>\n/* five */\na { color: red }\n</style>\n<script>\n// six\nconst a: string = '// no';\n</script>\n";
        assert_eq!(
            texts(source),
            [
                "// one",
                "/* two */",
                "<!-- three -->",
                "/* four */",
                "/* five */",
                "// six"
            ]
        );
    }

    #[test]
    fn a_comment_keeps_its_line() {
        let source = "---\nconst a = 1;\n---\n<p>é</p>\n<style>\n  /* one */\n</style>\n";
        assert_eq!(comments(source).unwrap()[0].line_in(source), 6);
    }

    #[test]
    fn text_and_links_are_not_comments() {
        let source = "<p>Don't read https://a.b // this /* either */</p>\n<a href=\"https://a.b/*\" title='// no'>it's</a>\n<img src=//a.b/c>\n";
        assert_eq!(texts(source), Vec::<String>::new());
    }

    #[test]
    fn elements_inside_expressions_hold_text() {
        let source = "<ul>{items.map((item) => <li>Don't // {item.name /* one */}</li>)}</ul>\n{open ? <b>it's // no</b> : <><i /><br>/* no */</>}\n{a < b && c > d // two\n}\n";
        assert_eq!(texts(source), ["/* one */", "// two"]);
    }

    #[test]
    fn a_function_can_return_an_element() {
        let source = "{items.map((item) => {\n  // one\n  return <li>https://a.b</li>;\n})}\n";
        assert_eq!(texts(source), ["// one"]);
    }

    #[test]
    fn strings_templates_and_patterns_are_not_comments() {
        let source = "<p class={`a // ${b /* one */} /* no */`} data-a={'\\' // no'}>{c.replace(/[/\"]\\/*/g, \"/* no */\") / 2 / 3}</p>\n";
        assert_eq!(texts(source), ["/* one */"]);
    }

    #[test]
    fn a_tag_can_hold_comments() {
        let source = "<a\n  // one\n  href=\"b\" /* two */\n>c</a>\n";
        assert_eq!(texts(source), ["// one", "/* two */"]);
    }

    #[test]
    fn a_component_with_no_frontmatter_is_read() {
        assert_eq!(
            texts("<!doctype html>\n<Card.Row />\n<!-- one -->"),
            ["<!-- one -->"]
        );
    }

    #[test]
    fn a_component_it_cant_read_is_not_skipped() {
        for source in [
            "<p>\n<b>a</p>\n",
            "<p>a\n",
            "</p>\n",
            "{a\n",
            "---\nconst a = 1;\n",
            "---\nconst = ;\n---\n",
            "<style>a {}\n",
        ] {
            let problem = comments(source).expect_err(source);
            assert!(problem.starts_with("the check can't read line"), "{source}");
        }
    }
}
