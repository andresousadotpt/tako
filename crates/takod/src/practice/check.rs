use super::body::{self, Body};
use super::item::{Format, Item};

pub const GAP: &str = "____";
const CHOICES: std::ops::RangeInclusive<usize> = 2..=4;
const LINES_TO_ORDER: std::ops::RangeInclusive<usize> = 3..=8;

pub fn fits_its_format(item: &Item, source: Option<&str>) -> Result<(), String> {
    let head = &item.head;
    choices(head.format, &head.choices, head.right)?;
    code(head.format, head.code.as_deref(), source)?;
    lines_in_order(head.format, &head.in_order, source)?;
    if head.format.needs_a_command() && head.command.is_none() {
        return Err("This format needs a command that an arm ran in this task.".to_string());
    }
    Ok(())
}

fn choices(format: Format, choices: &[String], right: Option<usize>) -> Result<(), String> {
    if !format.has_choices() {
        return leave_out(choices.is_empty() && right.is_none(), "choices and right");
    }
    let mut names: Vec<String> = choices.iter().map(|own| own.to_lowercase()).collect();
    names.sort_unstable();
    names.dedup();
    if !CHOICES.contains(&choices.len()) || names.len() != choices.len() {
        return Err("Give 2 to 4 choices that differ.".to_string());
    }
    if !right.is_some_and(|right| (1..=choices.len()).contains(&right)) {
        return Err("right is the number of the right choice. The first one is 1.".to_string());
    }
    Ok(())
}

fn code(format: Format, code: Option<&str>, source: Option<&str>) -> Result<(), String> {
    if !format.shows_code() {
        return leave_out(code.is_none(), "code");
    }
    let code = code.ok_or("This format needs the code it asks about.")?;
    match format {
        Format::Coding if code.matches(GAP).count() != 1 => Err(format!(
            "Put {GAP} once in the code, where the user writes."
        )),
        Format::Drill => body_of_a_drill(code, source),
        Format::Trace if !are_in_order(code.lines(), source) => {
            Err("Copy the code as it is in the source.".to_string())
        }
        _ => Ok(()),
    }
}

fn body_of_a_drill(code: &str, source: Option<&str>) -> Result<(), String> {
    let body = source.and_then(|source| Body::in_source(code, source));
    let body = body.ok_or_else(|| {
        format!(
            "Copy the whole function as it is in the source, with {GAP} on a line of its own in place of its body."
        )
    })?;
    if body.says.lines().count() > body::MOST_LINES {
        return Err(format!(
            "Pick a function with a body of at most {} lines.",
            body::MOST_LINES
        ));
    }
    Ok(())
}

fn lines_in_order(format: Format, lines: &[String], source: Option<&str>) -> Result<(), String> {
    if format != Format::OrderLines {
        return leave_out(lines.is_empty(), "in_order");
    }
    if !LINES_TO_ORDER.contains(&lines.len()) {
        return Err("Give 3 to 8 lines, in their right order.".to_string());
    }
    if !are_in_order(lines.iter().map(String::as_str), source) {
        return Err("Copy the lines as they are in the source, in the same order.".to_string());
    }
    Ok(())
}

fn are_in_order<'a>(lines: impl Iterator<Item = &'a str>, source: Option<&str>) -> bool {
    let mut left = source.unwrap_or_default().lines().map(str::trim);
    let mut shown = lines.map(str::trim).filter(|line| !line.is_empty());
    shown.all(|line| left.any(|own| own == line))
}

fn leave_out(is_left_out: bool, field: &str) -> Result<(), String> {
    if is_left_out {
        Ok(())
    } else {
        Err(format!("Leave out {field}. This format has none."))
    }
}

#[cfg(test)]
mod tests {
    use super::super::item::{Source, samples::why_a_key};
    use super::*;

    const SOURCE: &str = "  const key = make()\n  if (seen(key)) return\n  save()\n  remember(key)";

    fn item(format: Format) -> Item {
        let source = Source::Doc {
            doc: "https://example.com".to_string(),
            tier: 1,
            version: None,
        };
        let mut item = why_a_key(source);
        item.head.format = format;
        if !format.has_choices() {
            item.head.choices.clear();
            item.head.right = None;
        }
        item
    }

    fn fits(item: &Item) -> bool {
        fits_its_format(item, Some(SOURCE)).is_ok()
    }

    fn all(lines: &[&str]) -> Vec<String> {
        lines.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn a_question_and_an_answer_are_enough_for_the_simple_ones() {
        for format in [Format::Flashcard, Format::Explain] {
            assert!(fits(&item(format)), "{format:?}");
        }
        let mut with_choices = item(Format::Flashcard);
        with_choices.head.choices = all(&["a", "b"]);
        assert!(!fits(&with_choices));
    }

    #[test]
    fn choices_differ_and_one_is_right() {
        let mut item = item(Format::MultipleChoice);
        assert!(fits(&item));
        for right in [None, Some(0), Some(4)] {
            item.head.right = right;
            assert!(!fits(&item), "{right:?}");
        }
        item.head.right = Some(1);
        item.head.choices = all(&["Once", "once"]);
        assert!(!fits(&item));
    }

    #[test]
    fn code_you_trace_or_put_in_order_is_the_real_code() {
        let mut order = item(Format::OrderLines);
        assert!(!fits(&order));
        order.head.in_order = all(&["const key = make()", "save()", "remember(key)"]);
        assert!(fits(&order));
        order.head.in_order.swap(0, 1);
        assert!(!fits(&order));

        let mut trace = item(Format::Trace);
        trace.head.code = Some("if (seen(key)) return\nsave()".to_string());
        assert!(!fits(&trace));
        trace.head.command = Some("npm test".to_string());
        assert!(fits(&trace));
        trace.head.code = Some("save(key)".to_string());
        assert!(!fits(&trace));
    }

    #[test]
    fn a_drill_is_a_whole_function_of_the_source_with_a_small_body() {
        let mut drill = item(Format::Drill);
        assert!(!fits(&drill));
        drill.head.code = Some("const key = make()\n  ____\nremember(key)".to_string());
        assert!(fits(&drill));
        assert!(fits_its_format(&drill, None).is_err());
        drill.head.code = Some("const key = make()\n  ____\nforget(key)".to_string());
        assert!(!fits(&drill));

        drill.head.code = Some("wait() {\n  ____\n}".to_string());
        let with_lines = |count| format!("wait() {{\n{}}}", "  go()\n".repeat(count));
        assert!(fits_its_format(&drill, Some(&with_lines(15))).is_ok());
        assert!(fits_its_format(&drill, Some(&with_lines(16))).is_err());
    }

    #[test]
    fn a_coding_item_has_one_gap() {
        let mut coding = item(Format::Coding);
        coding.head.command = Some("npm test".to_string());
        coding.head.code = Some("return 200 * ____".to_string());
        assert!(fits(&coding));
        coding.head.code = Some("return 200".to_string());
        assert!(!fits(&coding));
    }
}
