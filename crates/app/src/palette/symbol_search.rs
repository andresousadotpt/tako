use gpui_kit_assets::IconName;
use tako_protocol::CallError;
use tako_protocol::language_server::{LanguageServerFindSymbolsParams, LanguageServerFoundSymbols};
use tako_protocol::repo_or_folder::RepoOrFolder;
use tako_protocol::types::SessionId;

use crate::actions::SearchSymbols;
use crate::labels::symbol_search::symbols_in;
use crate::palette::files::Answer;
use crate::palette::registry::{PaletteAction, When};

pub const PALETTE_ACTIONS: &[PaletteAction] = &[
    symbols_action(RepoOrFolder::Repo),
    symbols_action(RepoOrFolder::Folder),
];

const fn symbols_action(own: RepoOrFolder) -> PaletteAction {
    PaletteAction {
        name: symbols_in(own),
        keywords: &["workspace symbols"],
        icon: IconName::Braces,
        when: When::OnCodeIn(own),
        action: || Box::new(SearchSymbols),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolQuery {
    pub session: SessionId,
    pub text: String,
    pub server_changes: u64,
}

impl SymbolQuery {
    pub fn params(&self) -> LanguageServerFindSymbolsParams {
        LanguageServerFindSymbolsParams {
            session: self.session.clone(),
            query: self.text.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundSymbols {
    pub session: SessionId,
    pub text: String,
    pub answer: LanguageServerFoundSymbols,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum ShownSymbols {
    #[default]
    Nothing,
    NoSession,
    WaitForTakod,
    Finding,
    Found(FoundSymbols),
    Failed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wanted {
    New,
    Same,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CallNumber(u64);

#[derive(Default)]
pub struct SymbolSearch {
    wanted: Option<SymbolQuery>,
    newest_call: CallNumber,
    is_answered: bool,
    shown: ShownSymbols,
}

impl SymbolSearch {
    pub fn shown(&self) -> &ShownSymbols {
        &self.shown
    }

    pub fn show_instead(&mut self, shown: ShownSymbols) {
        self.forget_the_query();
        self.shown = shown;
    }

    pub fn forget_the_query(&mut self) {
        self.wanted = None;
        self.drop_older_answers();
    }

    fn drop_older_answers(&mut self) {
        self.newest_call.0 += 1;
        self.is_answered = false;
    }

    pub fn want(&mut self, query: SymbolQuery) -> Wanted {
        if self.wanted.as_ref() == Some(&query) {
            return Wanted::Same;
        }
        self.wanted = Some(query);
        self.drop_older_answers();
        if !matches!(self.shown, ShownSymbols::Found(_)) {
            self.shown = ShownSymbols::Finding;
        }
        Wanted::New
    }

    pub fn next_call(&self) -> Option<(CallNumber, LanguageServerFindSymbolsParams)> {
        let wanted = self.wanted.as_ref()?;
        Some((self.newest_call, wanted.params()))
    }

    pub fn has_the_newest(&self) -> bool {
        self.wanted.is_none() || self.is_answered
    }

    pub fn has_failed(&self) -> bool {
        matches!(self.shown, ShownSymbols::Failed(_))
    }

    pub fn answer(
        &mut self,
        call: CallNumber,
        answer: Result<LanguageServerFoundSymbols, CallError>,
    ) -> Answer {
        let Some(wanted) = self
            .wanted
            .as_ref()
            .filter(|_| call == self.newest_call && !self.is_answered)
        else {
            return Answer::Old;
        };
        self.shown = match answer {
            Ok(answer) => ShownSymbols::Found(FoundSymbols {
                session: wanted.session.clone(),
                text: wanted.text.clone(),
                answer,
            }),
            Err(CallError::Closed) => return Answer::Old,
            Err(error) => ShownSymbols::Failed(error.to_string()),
        };
        self.is_answered = true;
        Answer::Newest
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(text: &str) -> SymbolQuery {
        SymbolQuery {
            session: SessionId("api".to_string()),
            text: text.to_string(),
            server_changes: 0,
        }
    }

    fn call(search: &SymbolSearch) -> CallNumber {
        search.next_call().unwrap().0
    }

    fn found() -> Result<LanguageServerFoundSymbols, CallError> {
        Ok(LanguageServerFoundSymbols::default())
    }

    fn shown_text(search: &SymbolSearch) -> Option<&str> {
        match search.shown() {
            ShownSymbols::Found(found) => Some(&found.text),
            _ => None,
        }
    }

    #[test]
    fn an_answer_to_older_text_is_dropped() {
        let mut search = SymbolSearch::default();
        assert_eq!(search.want(query("re")), Wanted::New);
        let older = call(&search);
        assert_eq!(search.want(query("retry")), Wanted::New);
        let newest = call(&search);
        assert_eq!(search.answer(older, found()), Answer::Old);
        assert_eq!(search.shown(), &ShownSymbols::Finding);
        assert!(!search.has_the_newest());
        assert_eq!(search.answer(newest, found()), Answer::Newest);
        assert_eq!(shown_text(&search), Some("retry"));
        assert!(search.has_the_newest());
    }

    #[test]
    fn the_last_symbols_stay_until_new_ones_come() {
        let mut search = SymbolSearch::default();
        search.want(query("re"));
        search.answer(call(&search), found());
        search.want(query("retry"));
        assert_eq!(shown_text(&search), Some("re"));
    }

    #[test]
    fn the_same_text_is_asked_again_only_when_a_server_changed() {
        let mut search = SymbolSearch::default();
        search.want(query("retry"));
        search.answer(call(&search), found());
        assert_eq!(search.want(query("retry")), Wanted::Same);
        let after_a_change = SymbolQuery {
            server_changes: 1,
            ..query("retry")
        };
        assert_eq!(search.want(after_a_change), Wanted::New);
    }

    #[test]
    fn nothing_comes_after_the_search_ends() {
        let mut search = SymbolSearch::default();
        search.want(query("retry"));
        let asked = call(&search);
        search.show_instead(ShownSymbols::WaitForTakod);
        assert_eq!(search.answer(asked, found()), Answer::Old);
        assert_eq!(search.shown(), &ShownSymbols::WaitForTakod);
        assert_eq!(search.next_call(), None);
    }
}
