use std::collections::BTreeMap;
use std::ops::Range;
use std::path::Path;
use std::rc::Rc;

use futures::FutureExt;
use futures::future::Shared;
use gpui::{Context, Task};
use gpui_component::Rope;
use gpui_component::input::RopeExt;
use tako_protocol::language_server::{LanguageServerPlaces, LanguageServerPlacesParams, PlaceKind};

use super::places::place_at;
use crate::editor::view::EditorView;

pub type Finding = Shared<Task<Option<Rc<LanguageServerPlaces>>>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AskedBy {
    You,
    TheMouse,
}

#[derive(Default)]
pub struct Lookups {
    newest: BTreeMap<PlaceKind, Lookup>,
}

struct Lookup {
    word: Range<usize>,
    edits_seen: u64,
    asked_by: AskedBy,
    finding: Finding,
}

impl Lookup {
    fn is_for(&self, word: &Range<usize>, edits_seen: u64) -> bool {
        let had_no_answer = matches!(self.finding.peek(), Some(None));
        &self.word == word && self.edits_seen == edits_seen && !had_no_answer
    }

    fn you_wait_for_it(&self) -> bool {
        self.asked_by == AskedBy::You && self.finding.peek().is_none()
    }
}

impl EditorView {
    pub(super) fn find_places(
        &mut self,
        kind: PlaceKind,
        asked_by: AskedBy,
        path: &Path,
        text: &Rope,
        offset: usize,
        cx: &mut Context<EditorView>,
    ) -> Option<Finding> {
        let link = self.language.links.get_mut(path)?;
        let word = text.word_range(offset).unwrap_or(offset..offset);
        let edits_seen = link.sync.edits_seen();
        if let Some(lookup) = link.lookups.newest.get_mut(&kind) {
            if lookup.is_for(&word, edits_seen) {
                if asked_by == AskedBy::You {
                    lookup.asked_by = AskedBy::You;
                }
                return Some(lookup.finding.clone());
            }
            if asked_by == AskedBy::TheMouse && lookup.you_wait_for_it() {
                return None;
            }
        }
        let (sent, at, path) = (link.when_sent(), place_at(text, offset), path.to_path_buf());
        let finding = cx
            .spawn(async move |view, cx| {
                let version = sent.await.ok()?;
                let asking = view
                    .update(cx, |view, cx| {
                        let link = view.language.links.get(&path)?;
                        let is_same_text = link.sync.edits_seen() == edits_seen;
                        let params = LanguageServerPlacesParams {
                            path,
                            version,
                            at,
                            kind,
                        };
                        is_same_text.then(|| {
                            view.connection
                                .update(cx, |connection, cx| connection.find_places(params, cx))
                        })
                    })
                    .ok()??;
                let found = asking.await.ok()?;
                (found.version == version).then(|| Rc::new(found))
            })
            .shared();
        let lookup = Lookup {
            word,
            edits_seen,
            asked_by,
            finding: finding.clone(),
        };
        link.lookups.newest.insert(kind, lookup);
        Some(finding)
    }
}
