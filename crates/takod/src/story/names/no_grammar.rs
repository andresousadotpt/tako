use super::{Names, Source};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grammar {}

impl Grammar {
    pub fn of(_path: &str) -> Option<Grammar> {
        None
    }

    pub fn names(self, _source: &Source, _is_time_over: &dyn Fn() -> bool) -> Option<Names> {
        match self {}
    }
}
