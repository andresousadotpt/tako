use std::env;

use tako_protocol::session::{SessionDeleteParams, UncommittedChangesData};
use tako_protocol::terminal::TerminalsRunningData;
use tako_protocol::types::SessionId;
use tako_protocol::{CallError, code};

use super::question::{Question, RepoFolders, questions};
use super::terminals::about_terminals;

#[derive(Clone)]
pub struct Confirmed {
    pub params: SessionDeleteParams,
    takod: u64,
}

impl Confirmed {
    pub fn nothing(session: SessionId, takod: u64) -> Confirmed {
        Confirmed {
            params: SessionDeleteParams {
                session,
                discard: Vec::new(),
                delete_anyway: Vec::new(),
                end_terminals: Vec::new(),
            },
            takod,
        }
    }

    pub fn is_nothing(&self) -> bool {
        self.params.discard.is_empty()
            && self.params.delete_anyway.is_empty()
            && self.params.end_terminals.is_empty()
    }

    pub fn still_true_for(mut self, takod: u64) -> Confirmed {
        if self.takod != takod {
            self.params.end_terminals.clear();
            self.takod = takod;
        }
        self
    }
}

pub enum Unconfirmed {
    Terminals(TerminalsRunningData),
    Work(UncommittedChangesData),
}

impl Unconfirmed {
    pub fn of(error: &CallError) -> Option<Unconfirmed> {
        let CallError::Rpc(error) = error else {
            return None;
        };
        match error.code {
            code::TERMINALS_RUNNING => {
                let running: TerminalsRunningData = error.data_as()?;
                (!running.terminals.is_empty()).then_some(Unconfirmed::Terminals(running))
            }
            code::UNCOMMITTED_CHANGES => {
                let lost: UncommittedChangesData = error.data_as()?;
                let has_work =
                    !lost.worktrees.is_empty() || !lost.gone.is_empty() || lost.scratch.is_some();
                has_work.then_some(Unconfirmed::Work(lost))
            }
            _ => None,
        }
    }

    pub fn forget_in(&self, params: &mut SessionDeleteParams) {
        match self {
            Unconfirmed::Terminals(_) => params.end_terminals.clear(),
            Unconfirmed::Work(_) => {
                params.discard.clear();
                params.delete_anyway.clear();
            }
        }
    }

    pub fn questions(self, folders: &RepoFolders) -> Vec<Question> {
        match self {
            Unconfirmed::Terminals(running) => vec![about_terminals(&running, folders)],
            Unconfirmed::Work(lost) => questions(lost, folders, env::home_dir().as_deref()),
        }
    }
}
