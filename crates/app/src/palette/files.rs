use std::path::PathBuf;

use tako_protocol::CallError;
use tako_protocol::file::FileFindResult;
use tako_protocol::types::SessionId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileQuery {
    pub session: SessionId,
    pub text: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum ShownFiles {
    #[default]
    Nothing,
    WaitForTakod {
        folders: Vec<PathBuf>,
    },
    Finding,
    Found {
        session: SessionId,
        found: FileFindResult,
    },
    Failed(String),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Answer {
    Newest,
    Old,
}

#[derive(Default)]
pub struct FileSearch {
    wanted: Option<FileQuery>,
    asked: Option<FileQuery>,
    answered: Option<FileQuery>,
    shown: ShownFiles,
}

impl FileSearch {
    pub fn shown(&self) -> &ShownFiles {
        &self.shown
    }

    pub fn clear(&mut self) {
        self.forget_the_answer();
        self.shown = ShownFiles::Nothing;
    }

    pub fn wait_for_takod(&mut self, folders: &[PathBuf]) {
        self.forget_the_answer();
        self.shown = ShownFiles::WaitForTakod {
            folders: folders.to_vec(),
        };
    }

    fn forget_the_answer(&mut self) {
        self.wanted = None;
        self.answered = None;
    }

    pub fn want(&mut self, query: FileQuery) {
        self.wanted = Some(query);
        if matches!(
            self.shown,
            ShownFiles::Nothing | ShownFiles::WaitForTakod { .. }
        ) {
            self.shown = ShownFiles::Finding;
        }
    }

    pub fn next_call(&mut self) -> Option<FileQuery> {
        if self.asked.is_some() || !self.is_on_its_way() {
            return None;
        }
        self.asked = self.wanted.clone();
        self.asked.clone()
    }

    pub fn is_on_its_way(&self) -> bool {
        self.wanted.is_some() && self.wanted != self.answered
    }

    pub fn answer(&mut self, answer: Result<FileFindResult, CallError>) -> Answer {
        let asked = self.asked.take();
        if asked != self.wanted {
            return Answer::Old;
        }
        let Some(FileQuery { session, .. }) = asked.clone() else {
            return Answer::Old;
        };
        self.answered = asked;
        self.shown = match answer {
            Ok(found) => ShownFiles::Found { session, found },
            Err(CallError::Closed) => return Answer::Old,
            Err(error) => ShownFiles::Failed(error.to_string()),
        };
        Answer::Newest
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(text: &str) -> FileQuery {
        FileQuery {
            session: SessionId("api".to_string()),
            text: text.to_string(),
        }
    }

    fn found(path: &str) -> FileFindResult {
        FileFindResult {
            files: Vec::new(),
            failed: vec![PathBuf::from(path)],
            cut_short: Vec::new(),
        }
    }

    #[test]
    fn it_asks_the_newest_query_when_the_last_answer_arrives() {
        let mut search = FileSearch::default();
        search.want(query("c"));
        assert_eq!(search.next_call(), Some(query("c")));
        search.want(query("cl"));
        assert_eq!(search.next_call(), None);
        search.want(query("cli"));
        assert_eq!(search.next_call(), None);
        assert_eq!(search.answer(Ok(found("/old"))), Answer::Old);
        assert_eq!(search.shown(), &ShownFiles::Finding);
        assert_eq!(search.next_call(), Some(query("cli")));
        assert_eq!(search.answer(Ok(found("/new"))), Answer::Newest);
        assert!(!search.is_on_its_way());
        assert_eq!(search.next_call(), None);
    }

    #[test]
    fn the_last_files_stay_until_new_ones_arrive() {
        let mut search = FileSearch::default();
        search.want(query("c"));
        search.next_call();
        search.answer(Ok(found("/work/web")));
        let before = search.shown().clone();
        search.want(query("cl"));
        assert_eq!(search.shown(), &before);
        search.clear();
        assert_eq!(search.shown(), &ShownFiles::Nothing);
    }

    #[test]
    fn it_asks_again_after_takod_comes_back() {
        let mut search = FileSearch::default();
        search.want(query("c"));
        search.next_call();
        search.wait_for_takod(&[PathBuf::from("/work/api")]);
        assert_eq!(search.answer(Err(CallError::Closed)), Answer::Old);
        assert!(matches!(search.shown(), ShownFiles::WaitForTakod { .. }));
        search.want(query("c"));
        assert_eq!(search.shown(), &ShownFiles::Finding);
        assert_eq!(search.next_call(), Some(query("c")));
    }
}
