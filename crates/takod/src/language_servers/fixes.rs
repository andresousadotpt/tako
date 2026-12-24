use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use lsp_types::{
    CodeAction, CodeActionContext, CodeActionKind, CodeActionOrCommand, CodeActionParams,
    Diagnostic, Range, TextDocumentIdentifier,
};
use tako_protocol::language_server::{Fix, FixId, FixKind, MAX_FIXES, TextPlace, TextSpan};
use tako_protocol::name_match::is_part_of_a_word;

use super::answers::shortened;
use super::documents::{floor_char_boundary, line_of, small};
use super::edit_sets::KnownTexts;

const LONGEST_TITLE: usize = 200;
const PART_OF_A_KIND: char = '.';

static NEXT_FIX: AtomicU64 = AtomicU64::new(1);

pub fn params(
    text_document: TextDocumentIdentifier,
    range: Range,
    kinds: Vec<CodeActionKind>,
    problems: Vec<Diagnostic>,
) -> CodeActionParams {
    CodeActionParams {
        text_document,
        range,
        context: CodeActionContext {
            diagnostics: problems,
            only: Some(kinds),
            trigger_kind: None,
        },
        work_done_progress_params: Default::default(),
        partial_result_params: Default::default(),
    }
}

pub fn inside_the_word(text: &str, span: TextSpan) -> TextSpan {
    let line = line_of(text, span.start.line);
    let (before, after) = line.split_at(floor_char_boundary(line, span.start.column as usize));
    let is_in_a_word = before.chars().next_back().is_some_and(is_part_of_a_word);
    let first_letter = after
        .chars()
        .next()
        .filter(|letter| is_part_of_a_word(*letter));
    match first_letter {
        Some(letter) if span.start == span.end && !is_in_a_word => {
            let column = small(before.len() + letter.len_utf8());
            let place = TextPlace {
                line: span.start.line,
                column,
            };
            TextSpan {
                start: place,
                end: place,
            }
        }
        _ => span,
    }
}

pub fn problems_at(problems: Vec<Diagnostic>, range: Range) -> Vec<Diagnostic> {
    let touches = |problem: &Range| problem.start <= range.end && range.start <= problem.end;
    let at_the_range = problems
        .into_iter()
        .filter(|problem| touches(&problem.range));
    at_the_range.collect()
}

pub fn that_only_edit(
    found: Vec<CodeActionOrCommand>,
    kinds: &[CodeActionKind],
) -> Vec<CodeAction> {
    let only_edits = found.into_iter().filter_map(|found| match found {
        CodeActionOrCommand::Command(_) => None,
        CodeActionOrCommand::CodeAction(action) => only_edits(&action, kinds).then_some(action),
    });
    only_edits.collect()
}

fn only_edits(action: &CodeAction, kinds: &[CodeActionKind]) -> bool {
    let is_the_kind = kinds.iter().any(|kind| is_a(action, kind));
    let has_edits = action.edit.is_some() || action.data.is_some();
    is_the_kind && has_edits && action.command.is_none() && action.disabled.is_none()
}

pub fn is_a(action: &CodeAction, kind: &CodeActionKind) -> bool {
    let found = action.kind.as_ref();
    let rest = found.and_then(|found| found.as_str().strip_prefix(kind.as_str()));
    rest.is_some_and(|rest| rest.is_empty() || rest.starts_with(PART_OF_A_KIND))
}

#[derive(Debug)]
struct Kept {
    opening: u64,
    version: i32,
    texts: KnownTexts,
    actions: Vec<(FixId, CodeAction)>,
}

#[derive(Debug, Clone, Default)]
pub struct KeptFixes(Arc<Mutex<HashMap<PathBuf, Kept>>>);

pub struct FoundFixes {
    pub opening: u64,
    pub version: i32,
    pub texts: KnownTexts,
    pub actions: Vec<CodeAction>,
}

impl KeptFixes {
    pub fn keep(&self, file: &Path, found: FoundFixes) -> Vec<Fix> {
        let mut actions = found.actions;
        actions.sort_by_key(|action| kind(action) == FixKind::Refactoring);
        actions.truncate(MAX_FIXES);
        let actions: Vec<(FixId, CodeAction)> = actions
            .into_iter()
            .map(|action| (FixId(NEXT_FIX.fetch_add(1, Ordering::Relaxed)), action))
            .collect();
        let fixes = actions.iter().map(|(id, action)| Fix {
            id: *id,
            title: title(&action.title),
            kind: kind(action),
        });
        let fixes = fixes.collect();
        let kept = Kept {
            opening: found.opening,
            version: found.version,
            texts: found.texts,
            actions,
        };
        self.kept().insert(file.to_path_buf(), kept);
        fixes
    }

    pub fn find(
        &self,
        file: &Path,
        opening: u64,
        version: i32,
        id: FixId,
    ) -> Option<(CodeAction, KnownTexts)> {
        let kept = self.kept();
        let kept = kept
            .get(file)
            .filter(|kept| kept.opening == opening && kept.version == version)?;
        let mut actions = kept.actions.iter();
        let (_, action) = actions.find(|(kept, _)| *kept == id)?;
        Some((action.clone(), kept.texts.clone()))
    }

    pub fn close(&self, file: &Path) {
        self.kept().remove(file);
    }

    fn kept(&self) -> MutexGuard<'_, HashMap<PathBuf, Kept>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn kind(action: &CodeAction) -> FixKind {
    if is_a(action, &CodeActionKind::REFACTOR) {
        FixKind::Refactoring
    } else {
        FixKind::QuickFix
    }
}

fn title(title: &str) -> String {
    let words: Vec<&str> = title.split_whitespace().collect();
    shortened(&words.join(" "), LONGEST_TITLE)
}

#[cfg(test)]
mod tests {
    use lsp_types::{CodeActionDisabled, Command, Position, TextEdit, Url, WorkspaceEdit};
    use serde_json::json;

    use super::*;

    const FILE: &str = "/work/retry.rs";

    fn on_line(line: u32, start: u32, end: u32) -> Range {
        Range::new(Position::new(line, start), Position::new(line, end))
    }

    fn action(title: &str) -> CodeAction {
        CodeAction {
            title: title.to_string(),
            kind: Some(CodeActionKind::QUICKFIX),
            data: Some(json!({ "id": title })),
            ..CodeAction::default()
        }
    }

    fn edits(path: &str) -> Option<WorkspaceEdit> {
        let edit = TextEdit::new(Range::default(), "a".to_string());
        let url = Url::from_file_path(path).unwrap();
        Some(WorkspaceEdit::new([(url, vec![edit])].into()))
    }

    fn titles(actions: Vec<CodeAction>) -> Vec<String> {
        let found = actions.into_iter().map(CodeActionOrCommand::from).collect();
        let kept = that_only_edit(found, &[CodeActionKind::QUICKFIX]);
        kept.into_iter().map(|action| action.title).collect()
    }

    fn keep(fixes: &KeptFixes, opening: u64, version: i32, actions: Vec<CodeAction>) -> Vec<Fix> {
        let texts = KnownTexts::now(Vec::new());
        let found = FoundFixes {
            opening,
            version,
            texts,
            actions,
        };
        fixes.keep(Path::new(FILE), found)
    }

    fn command() -> Command {
        Command::new("Run".to_string(), "server.run".to_string(), None)
    }

    #[test]
    fn a_fix_that_needs_a_command_is_left_out() {
        let with_a_command = CodeAction {
            edit: edits(FILE),
            command: Some(command()),
            ..action("command")
        };
        assert_eq!(titles(vec![with_a_command, action("edit")]), ["edit"]);
        let only_a_command = vec![CodeActionOrCommand::Command(command())];
        assert!(that_only_edit(only_a_command, &[CodeActionKind::QUICKFIX]).is_empty());
    }

    #[test]
    fn quick_fixes_come_before_refactorings() {
        let refactoring = CodeAction {
            kind: Some(CodeActionKind::REFACTOR_EXTRACT),
            ..action("refactoring")
        };
        let kinds = [CodeActionKind::QUICKFIX, CodeActionKind::REFACTOR];
        let found = vec![refactoring.into(), action("fix").into()];
        let found = that_only_edit(found, &kinds);
        let fixes = keep(&KeptFixes::default(), 1, 1, found);
        let found: Vec<(&str, FixKind)> = fixes
            .iter()
            .map(|fix| (fix.title.as_str(), fix.kind))
            .collect();
        let expected = [
            ("fix", FixKind::QuickFix),
            ("refactoring", FixKind::Refactoring),
        ];
        assert_eq!(found, expected);
    }

    #[test]
    fn only_quick_fixes_you_can_use_are_in_the_list() {
        let refactoring = CodeAction {
            kind: Some(CodeActionKind::REFACTOR),
            ..action("refactoring")
        };
        let quick = CodeAction {
            kind: Some(CodeActionKind::from("quickfix.import")),
            ..action("import")
        };
        let disabled = CodeAction {
            disabled: Some(CodeActionDisabled {
                reason: "No".to_string(),
            }),
            ..action("disabled")
        };
        let empty = CodeAction {
            data: None,
            ..action("empty")
        };
        let found = titles(vec![refactoring, disabled, empty, quick]);
        assert_eq!(found, ["import"]);
    }

    #[test]
    fn a_caret_before_a_word_counts_as_in_it() {
        let asked_at = |column, end| {
            let place = |column| TextPlace { line: 1, column };
            let span = TextSpan {
                start: place(column),
                end: place(end),
            };
            inside_the_word("\na(élan)", span).start.column
        };
        assert_eq!((asked_at(2, 2), asked_at(4, 4)), (4, 4));
        assert_eq!((asked_at(7, 7), asked_at(8, 8)), (7, 8));
        assert_eq!(asked_at(2, 7), 2);
    }

    #[test]
    fn a_problem_next_to_your_caret_counts() {
        let problem = |start, end| Diagnostic {
            range: on_line(1, start, end),
            ..Diagnostic::default()
        };
        let problems = vec![problem(0, 3), problem(3, 5), problem(5, 8), problem(6, 9)];
        assert_eq!(problems_at(problems, on_line(1, 5, 5)).len(), 2);
    }

    #[test]
    fn a_fix_is_only_for_the_text_it_was_found_in() {
        let fixes = KeptFixes::default();
        let file = Path::new(FILE);
        let first = keep(&fixes, 1, 4, vec![action("one\n  two")]);
        assert_eq!(first[0].title, "one two");
        assert!(fixes.find(file, 1, 4, first[0].id).is_some());
        assert!(fixes.find(file, 1, 5, first[0].id).is_none());
        assert!(fixes.find(file, 2, 4, first[0].id).is_none());
        let second = keep(&fixes, 1, 4, vec![action("three")]);
        assert_ne!(first[0].id, second[0].id);
        assert!(fixes.find(file, 1, 4, first[0].id).is_none());
        fixes.close(file);
        assert!(fixes.find(file, 1, 4, second[0].id).is_none());
    }

    #[test]
    fn a_list_has_a_limit() {
        let many = (0..MAX_FIXES + 1).map(|number| action(&number.to_string()));
        let fixes = keep(&KeptFixes::default(), 1, 1, many.collect());
        assert_eq!(fixes.len(), MAX_FIXES);
    }
}
