use std::collections::BTreeMap;

use tako_protocol::language_server::Language;
use tako_protocol::storage::RepoId;

use super::choice::Answers;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Question {
    pub repo: RepoId,
    pub language: Language,
}

#[derive(Debug, Default)]
pub struct KeptAnswers {
    unsaved: BTreeMap<Question, Answers>,
}

impl KeptAnswers {
    pub fn keep(&mut self, question: Question, answers: Answers) {
        self.unsaved.insert(question, answers);
    }

    pub fn take(&mut self, question: &Question) -> Option<Answers> {
        self.unsaved.remove(question)
    }

    pub fn forget(&mut self, question: &Question) {
        self.unsaved.remove(question);
    }
}
