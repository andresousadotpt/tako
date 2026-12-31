use gpui_kit_assets::IconName;
use tako_protocol::CallError;
use tako_protocol::index::{DocHit, DocKind, DocsSearchParams, DocsSearchResult};
use tako_protocol::note::NoteId;

use crate::labels::notes as texts;
use crate::palette::rows::{Group, Mark, Note, Pick, ROWS_PER_GROUP, Row, has_every_word};

const NOTES_TO_LOOK_AT: u32 = 50;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum ShownNotes {
    #[default]
    Nothing,
    Found(Vec<DocHit>),
    Failed(String),
}

#[derive(Default)]
pub struct NoteSearch {
    wanted: Option<String>,
    asked: Option<String>,
    answered: Option<String>,
    shown: ShownNotes,
}

impl NoteSearch {
    pub fn shown(&self) -> &ShownNotes {
        &self.shown
    }

    pub fn clear(&mut self) {
        self.wanted = None;
        self.answered = None;
        self.shown = ShownNotes::Nothing;
    }

    pub fn want(&mut self, text: String) {
        self.wanted = Some(text);
    }

    pub fn next_call(&mut self) -> Option<DocsSearchParams> {
        if self.asked.is_some() || self.wanted == self.answered {
            return None;
        }
        self.asked = self.wanted.clone();
        self.asked.clone().map(|query| DocsSearchParams {
            query,
            kinds: vec![DocKind::Note],
            limit: Some(NOTES_TO_LOOK_AT),
            ..DocsSearchParams::default()
        })
    }

    pub fn answer(&mut self, answer: Result<DocsSearchResult, CallError>) {
        let asked = self.asked.take();
        if asked != self.wanted {
            return;
        }
        self.shown = match answer {
            Ok(found) => ShownNotes::Found(found.hits),
            Err(CallError::Closed) => return,
            Err(error) => ShownNotes::Failed(error.to_string()),
        };
        self.answered = asked;
    }
}

pub fn group(query: &str, notes: &ShownNotes) -> Option<Group> {
    let heading = Group::with_heading(texts::TITLE);
    match notes {
        ShownNotes::Nothing => None,
        ShownNotes::Failed(error) => Some(Group {
            notes: vec![Note::Error(texts::cant_search_notes(error))],
            ..heading
        }),
        ShownNotes::Found(hits) => {
            let rows: Vec<Row> = hits
                .iter()
                .filter(|hit| has_every_word(&hit.title, query))
                .filter_map(|hit| Some(row(hit.note.clone()?, hit)))
                .take(ROWS_PER_GROUP)
                .collect();
            (!rows.is_empty()).then_some(Group { rows, ..heading })
        }
    }
}

fn row(note: NoteId, hit: &DocHit) -> Row {
    Row {
        pick: Pick::Note(note),
        mark: Mark::Icon(IconName::FileText),
        title: hit.title.clone(),
        detail: None,
        badges: hit.repo.iter().map(|repo| repo.0.clone()).collect(),
        waits: false,
        card: false,
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn hit(title: &str) -> DocHit {
        DocHit {
            path: PathBuf::from(format!("/Users/example/.tako/notes/{title}.md")),
            kind: DocKind::Note,
            note: Some(NoteId(title.to_string())),
            title: title.to_string(),
            snippet: String::new(),
            bot: None,
            repo: None,
            author: None,
            created: None,
        }
    }

    fn found(titles: &[&str]) -> DocsSearchResult {
        DocsSearchResult {
            hits: titles.iter().map(|title| hit(title)).collect(),
        }
    }

    fn titles(query: &str, notes: &ShownNotes) -> Vec<String> {
        let rows = group(query, notes).map(|group| group.rows);
        rows.into_iter().flatten().map(|row| row.title).collect()
    }

    #[test]
    fn it_lists_the_notes_with_your_words_in_the_title() {
        let hits = found(&["Retry the uploads", "Login with OAuth"]).hits;
        let notes = ShownNotes::Found(hits);
        assert_eq!(titles("retry up", &notes), ["Retry the uploads"]);
        assert!(group("timeout", &notes).is_none());
    }

    #[test]
    fn it_lists_five_notes_at_most() {
        let hits = found(&["note 1", "note 2", "note 3", "note 4", "note 5", "note 6"]).hits;
        assert_eq!(titles("note", &ShownNotes::Found(hits)).len(), 5);
    }

    #[test]
    fn it_asks_the_newest_words_when_the_last_answer_arrives() {
        let mut search = NoteSearch::default();
        search.want("r".to_string());
        assert_eq!(search.next_call().unwrap().query, "r");
        search.want("re".to_string());
        assert_eq!(search.next_call(), None);
        search.answer(Ok(found(&["Old"])));
        assert_eq!(search.shown(), &ShownNotes::Nothing);
        assert_eq!(search.next_call().unwrap().query, "re");
        search.answer(Ok(found(&["Retry"])));
        assert_eq!(search.shown(), &ShownNotes::Found(found(&["Retry"]).hits));
        assert_eq!(search.next_call(), None);
    }

    #[test]
    fn it_asks_again_after_takod_comes_back() {
        let mut search = NoteSearch::default();
        search.want("r".to_string());
        search.next_call();
        search.answer(Err(CallError::Closed));
        assert_eq!(search.next_call().unwrap().query, "r");
    }
}
