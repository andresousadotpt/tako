use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit_assets::IconName;

use crate::labels;
use crate::labels::text_search as text;
use crate::palette::instead::Instead;
use crate::palette::rows::{Again, Group, Mark, NameOf, Note, Pick, PickedFile, Row};
use crate::palette::text_search::{FileLines, FoundText, ShownText};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextLine {
    pub file: Rc<FileLines>,
    pub in_file: usize,
    pub in_all: usize,
}

impl TextLine {
    pub fn is_first_in_its_file(&self) -> bool {
        self.in_file == 0
    }

    pub fn to_open(&self) -> PickedFile {
        PickedFile {
            session: self.file.session.clone(),
            path: self.file.path(),
            at: Some(self.file.lines[self.in_file].at),
        }
    }
}

pub fn first_lines(shown: &ShownText) -> Option<Group> {
    let ShownText::Found(found) = shown else {
        return None;
    };
    (found.lines > 0).then(|| Group {
        rows: rows(found),
        more: found.is_cut_short.then_some(text::SHOWS_MORE),
        ..Group::with_heading(text::TEXT)
    })
}

pub fn list(
    typed: &str,
    shown: &ShownText,
    folders: &[PathBuf],
    name: NameOf<'_>,
    home: Option<&Path>,
) -> Result<Group, Instead> {
    let message = |title: &str, detail| Err(Instead::message(title, detail));
    match shown {
        ShownText::Nothing => message(
            text::TYPE_THE_TEXT,
            Some(text::looks_in(&names(folders, name))),
        ),
        ShownText::NoSession => message(
            labels::OPEN_A_SESSION_FIRST,
            Some(text::LOOKS_IN_A_SESSION.to_string()),
        ),
        ShownText::WaitForTakod => message(labels::WAITING_FOR_TAKOD, None),
        ShownText::WrongPattern(wrong) => Err(Instead::WrongPattern(text::wrong_pattern(wrong))),
        ShownText::Searching(folders) => Ok(group(
            Some(text::found_so_far(0)),
            vec![searching(folders, name)],
        )),
        ShownText::Failed(error) => {
            let error = text::cant_search_text(error);
            Ok(group(None, vec![to_try_again(error)]))
        }
        ShownText::Found(found) if found.has_no_match() => message(
            &text::no_text_matches(typed),
            Some(text::WHAT_IT_SKIPS.to_string()),
        ),
        ShownText::Found(found) => Ok(Group {
            rows: rows(found),
            ..group(Some(count(found)), notes(typed, found, name, home))
        }),
    }
}

fn group(count: Option<String>, notes: Vec<Note>) -> Group {
    Group {
        count,
        notes,
        ..Group::with_heading(text::TEXT)
    }
}

fn to_try_again(error: String) -> Note {
    Note::ErrorToTryAgain {
        error,
        again: Again::Text,
    }
}

fn rows(found: &FoundText) -> Vec<Row> {
    let lines = found
        .files
        .iter()
        .flat_map(|file| (0..file.lines.len()).map(move |in_file| (file, in_file)));
    lines
        .enumerate()
        .map(|(in_all, (file, in_file))| {
            let line = &file.lines[in_file];
            Row {
                mark: Mark::Icon(IconName::Menu),
                title: on_one_line(&line.text),
                pick: Pick::Text(TextLine {
                    file: Rc::clone(file),
                    in_file,
                    in_all,
                }),
                detail: None,
                badges: Vec::new(),
                waits: false,
                card: false,
            }
        })
        .collect()
}

fn count(found: &FoundText) -> String {
    if found.is_cut_short {
        text::only_the_first()
    } else if found.is_done {
        text::found_in(found.lines, found.files.len())
    } else {
        text::found_so_far(found.lines)
    }
}

fn notes(typed: &str, found: &FoundText, name: NameOf<'_>, home: Option<&Path>) -> Vec<Note> {
    let nothing = found.is_done && found.lines == 0;
    let nothing = nothing.then(|| Note::Detail(text::no_text_matches(typed)));
    let failed = found.failed.iter().map(|failed| {
        let folder = labels::home_path(&failed.folder, home);
        to_try_again(text::cant_read(&folder, &failed.reason))
    });
    let last = if found.is_cut_short {
        Some(Note::Detail(text::TYPE_MORE.to_string()))
    } else {
        (!found.is_done).then(|| searching(&found.searching, name))
    };
    nothing.into_iter().chain(failed).chain(last).collect()
}

fn searching(folders: &[PathBuf], name: NameOf<'_>) -> Note {
    Note::Detail(text::searching_in(&names(folders, name)))
}

fn names(folders: &[PathBuf], name: NameOf<'_>) -> Vec<String> {
    folders.iter().map(|folder| name(folder)).collect()
}

fn on_one_line(text: &str) -> String {
    let mut shown = String::with_capacity(text.len());
    for letter in text.chars() {
        if letter.is_control() {
            shown.extend(std::iter::repeat_n(' ', letter.len_utf8()));
        } else {
            shown.push(letter);
        }
    }
    shown
}

#[cfg(test)]
mod tests {
    use tako_protocol::file::{LineWithText, UnreadFolder};
    use tako_protocol::language_server::TextPlace;
    use tako_protocol::types::SessionId;

    use super::*;
    use crate::sessions::folder_name;

    fn found(lines: u32) -> FoundText {
        let file = FileLines {
            session: SessionId("api".to_string()),
            folder: PathBuf::from("/work/api"),
            path_in_folder: PathBuf::from("lib/net.ts"),
            repo: None,
            lines: (0..lines)
                .map(|line| {
                    let at = TextPlace { line, column: 4 };
                    LineWithText::new(at, "a\tretry".to_string(), std::iter::once(2..7))
                })
                .collect(),
            is_yours: false,
        };
        FoundText {
            lines: lines as usize,
            files: (lines > 0).then(|| Rc::new(file)).into_iter().collect(),
            is_done: true,
            ..FoundText::default()
        }
    }

    fn listed(found: FoundText) -> Result<Group, Instead> {
        let home = Path::new("/work");
        list(
            "retry",
            &ShownText::Found(found),
            &[],
            &folder_name,
            Some(home),
        )
    }

    #[test]
    fn a_line_opens_its_file_at_the_match() {
        let group = listed(found(2)).unwrap();
        assert_eq!(group.count.as_deref(), Some("2 in 1 file"));
        assert_eq!(group.rows[1].title, "a retry");
        let Pick::Text(line) = &group.rows[1].pick else {
            panic!("the row isn't a line");
        };
        let place = line.to_open();
        assert_eq!(place.path, Path::new("/work/api/lib/net.ts"));
        assert_eq!(place.at, Some(TextPlace { line: 1, column: 4 }));
        assert!(!line.is_first_in_its_file());
    }

    #[test]
    fn the_notes_say_what_is_missing() {
        let cut_short = FoundText {
            is_cut_short: true,
            ..found(2)
        };
        let group = listed(cut_short).unwrap();
        assert_eq!(group.count.as_deref(), Some("The first 1,000"));
        assert_eq!(
            group.notes,
            [Note::Detail("Type more to see fewer.".into())]
        );
        let searching = FoundText {
            is_done: false,
            searching: vec![PathBuf::from("/work/web"), PathBuf::from("/work/api")],
            ..found(2)
        };
        let group = listed(searching).unwrap();
        assert_eq!(group.count.as_deref(), Some("2 so far"));
        assert_eq!(group.notes, [Note::Detail("Searching web and api…".into())]);
    }

    #[test]
    fn a_scratch_folder_goes_by_no_name() {
        let folders = [PathBuf::from("/home/.tako/scratch/session")];
        let name = |_: &Path| "the scratch folder".to_string();
        let shown = ShownText::Searching(folders.to_vec());
        let group = list("retry", &shown, &folders, &name, None).unwrap();
        let searching = Note::Detail("Searching the scratch folder…".into());
        assert_eq!(group.notes, [searching]);
    }

    #[test]
    fn nothing_found_says_so_unless_a_folder_failed() {
        assert_eq!(
            listed(found(0)),
            Err(Instead::message(
                "No text matches “retry”",
                Some(text::WHAT_IT_SKIPS.into()),
            ))
        );
        let failed = FoundText {
            failed: vec![UnreadFolder {
                folder: PathBuf::from("/work/api"),
                reason: "permission denied".into(),
            }],
            ..found(0)
        };
        let error = "tako can't read ~/api: permission denied";
        assert_eq!(
            listed(failed).unwrap().notes,
            [
                Note::Detail("No text matches “retry”".into()),
                to_try_again(error.into()),
            ]
        );
    }

    #[test]
    fn a_control_character_becomes_as_many_spaces_as_it_has_bytes() {
        assert_eq!(on_one_line("a\u{85}b\rc"), "a  b c");
    }
}
