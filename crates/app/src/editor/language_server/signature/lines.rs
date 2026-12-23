use std::ops::Range;

use gpui_component::Rope;
use gpui_component::highlighter::{HighlightTheme, SyntaxHighlighter};
use tako_protocol::language_server::{Language, Signature};

use crate::parts::signature_card::{Piece, Styles};

const INDENT: &str = "  ";
const BODY: &str = " {}";

pub fn colors(
    signature: &Signature,
    language: Language,
    grammar: &str,
    theme: &HighlightTheme,
) -> Styles {
    let start = match language {
        Language::Typescript => "function ",
        Language::Rust => "",
    };
    let code = format!("{start}{}{BODY}", signature.label);
    let mut highlighter = SyntaxHighlighter::new(grammar);
    highlighter.update(None, &Rope::from(code.as_str()), None);
    let label = start.len()..start.len() + signature.label.len();
    let styles = highlighter.styles(&label, theme).into_iter();
    styles
        .map(|(range, style)| {
            let start = range.start.max(label.start) - label.start;
            let end = range.end.min(label.end).max(label.start) - label.start;
            (start..end, style)
        })
        .filter(|(range, _)| range.start < range.end)
        .collect()
}

pub fn on_one_line(signature: &Signature, styles: &Styles) -> Vec<Vec<Piece>> {
    let whole = 0..signature.label.len();
    vec![pieces(signature, styles, whole)]
}

pub fn one_per_line(signature: &Signature, styles: &Styles) -> Vec<Vec<Piece>> {
    let label = &signature.label;
    let spans = signature.parameters.iter();
    let spans: Vec<Range<usize>> = spans
        .map(|span| span.start as usize..span.end as usize)
        .collect();
    let (Some(first), Some(last)) = (spans.first(), spans.last()) else {
        return on_one_line(signature, styles);
    };
    let mut lines = vec![pieces(signature, styles, 0..first.start)];
    let next_starts = spans.iter().skip(1).map(|span| span.start);
    for (span, next) in spans.iter().zip(next_starts.chain([last.end])) {
        let end = span.end + label[span.end..next].trim_end().len();
        let mut line = vec![Piece {
            text: INDENT.into(),
            ..Piece::default()
        }];
        line.extend(pieces(signature, styles, span.start..end));
        lines.push(line);
    }
    let rest = label.len() - label[last.end..].trim_start_matches([',', ' ']).len();
    lines.push(pieces(signature, styles, rest..label.len()));
    lines
}

fn pieces(signature: &Signature, styles: &Styles, line: Range<usize>) -> Vec<Piece> {
    let active = signature
        .active
        .and_then(|active| signature.parameters.get(active))
        .map(|span| span.start as usize..span.end as usize)
        .filter(|active| line.start <= active.start && active.end <= line.end);
    let ranges = match active {
        Some(active) => vec![
            (line.start..active.start, false),
            (active.clone(), true),
            (active.end..line.end, false),
        ],
        None => vec![(line, false)],
    };
    ranges
        .into_iter()
        .filter(|(range, _)| !range.is_empty())
        .map(|(range, is_lit)| Piece {
            text: signature.label[range.clone()].to_string().into(),
            styles: styles_in(styles, &range),
            is_lit,
        })
        .collect()
}

fn styles_in(styles: &Styles, part: &Range<usize>) -> Styles {
    let styles = styles.iter().filter_map(|(range, style)| {
        let start = range.start.max(part.start);
        let end = range.end.min(part.end);
        (start < end).then(|| (start - part.start..end - part.start, *style))
    });
    styles.collect()
}

#[cfg(test)]
mod tests {
    use tako_protocol::language_server::LineSpan;

    use super::*;

    fn signature(label: &str, parameters: &[&str], active: Option<usize>) -> Signature {
        let spans = parameters.iter().map(|parameter| {
            let start = label.find(parameter).unwrap();
            LineSpan {
                start: start as u32,
                end: (start + parameter.len()) as u32,
            }
        });
        Signature {
            label: label.to_string(),
            parameters: spans.collect(),
            active,
            docs: None,
        }
    }

    fn texts(lines: &[Vec<Piece>]) -> Vec<String> {
        let text = |line: &Vec<Piece>| line.iter().map(|piece| piece.text.as_str()).collect();
        lines.iter().map(text).collect()
    }

    fn lit(lines: &[Vec<Piece>]) -> Vec<&str> {
        let pieces = lines.iter().flatten().filter(|piece| piece.is_lit);
        pieces.map(|piece| piece.text.as_str()).collect()
    }

    #[test]
    fn a_long_signature_has_one_parameter_per_line() {
        let long = signature(
            "request<T>(path: string, options: Options): Promise<T>",
            &["path: string", "options: Options"],
            Some(1),
        );
        let lines = one_per_line(&long, &Styles::default());
        let expected = [
            "request<T>(",
            "  path: string,",
            "  options: Options",
            "): Promise<T>",
        ];
        assert_eq!(texts(&lines), expected);
        assert_eq!(lit(&lines), ["options: Options"]);
        assert_eq!(texts(&on_one_line(&long, &Styles::default())), [long.label]);
    }

    #[test]
    fn a_signature_without_parameters_stays_on_one_line() {
        let none = signature("isFull(): boolean", &[], None);
        let lines = one_per_line(&none, &Styles::default());
        assert_eq!(texts(&lines), ["isFull(): boolean"]);
        assert!(lit(&lines).is_empty());
    }

    #[test]
    fn each_piece_keeps_its_colors() {
        let theme = HighlightTheme::default_light();
        let short = signature("sleep(ms: number): void", &["ms: number"], Some(0));
        let styles = colors(&short, Language::Typescript, "typescript", &theme);
        assert!(
            styles
                .iter()
                .all(|(range, _)| range.end <= short.label.len())
        );
        let lines = on_one_line(&short, &styles);
        let colored = lines[0].iter().find(|piece| piece.is_lit).unwrap();
        let types = colored
            .styles
            .iter()
            .map(|(range, _)| &colored.text[range.clone()]);
        assert!(types.into_iter().any(|text| text == "number"));
    }
}
