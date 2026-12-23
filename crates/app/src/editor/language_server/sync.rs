use tako_protocol::language_server::TextEdit;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InTakod {
    Closed,
    Open,
    Refused,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Open { version: i32 },
    Edit { version: i32, edits: Vec<TextEdit> },
    Save,
    Close,
}

#[derive(Debug)]
pub struct TextSync {
    in_takod: InTakod,
    is_wanted: bool,
    is_saved: bool,
    version: i32,
    unsent: Vec<TextEdit>,
    edits_seen: u64,
}

impl TextSync {
    pub fn new() -> TextSync {
        TextSync {
            in_takod: InTakod::Closed,
            is_wanted: true,
            is_saved: false,
            version: 0,
            unsent: Vec::new(),
            edits_seen: 0,
        }
    }

    pub fn edited(&mut self, edits: impl IntoIterator<Item = TextEdit>) {
        self.edits_seen += 1;
        if self.in_takod == InTakod::Open {
            self.unsent.extend(edits);
        }
    }

    pub fn edits_seen(&self) -> u64 {
        self.edits_seen
    }

    pub fn saved(&mut self) {
        self.is_saved = true;
    }

    pub fn open_again(&mut self) {
        self.is_wanted = true;
        self.in_takod = InTakod::Closed;
    }

    pub fn try_a_refused_text_again(&mut self) {
        if self.in_takod == InTakod::Refused {
            self.in_takod = InTakod::Closed;
        }
    }

    pub fn refused(&mut self) {
        self.in_takod = InTakod::Refused;
    }

    pub fn close(&mut self) {
        self.is_wanted = false;
    }

    pub fn sent_version(&self) -> Option<i32> {
        let is_all_sent = self.in_takod == InTakod::Open && self.unsent.is_empty();
        is_all_sent.then_some(self.version)
    }

    pub fn next_step(&mut self) -> Option<Step> {
        match self.in_takod {
            InTakod::Open if !self.is_wanted => {
                self.in_takod = InTakod::Closed;
                Some(Step::Close)
            }
            InTakod::Closed if self.is_wanted => {
                self.in_takod = InTakod::Open;
                self.unsent.clear();
                self.is_saved = false;
                self.version += 1;
                Some(Step::Open {
                    version: self.version,
                })
            }
            InTakod::Open if !self.unsent.is_empty() => {
                self.version += 1;
                Some(Step::Edit {
                    version: self.version,
                    edits: std::mem::take(&mut self.unsent),
                })
            }
            InTakod::Open if self.is_saved => {
                self.is_saved = false;
                Some(Step::Save)
            }
            InTakod::Open | InTakod::Closed | InTakod::Refused => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(text: &str) -> TextEdit {
        TextEdit {
            start: 0,
            old_end: 0,
            text: text.to_string(),
        }
    }

    fn opened() -> TextSync {
        let mut sync = TextSync::new();
        assert_eq!(sync.next_step(), Some(Step::Open { version: 1 }));
        sync
    }

    #[test]
    fn edits_made_in_the_meantime_go_together_in_order() {
        let mut sync = opened();
        sync.edited([edit("a")]);
        sync.edited([edit("b"), edit("c")]);
        assert_eq!(sync.sent_version(), None);
        let edits = vec![edit("a"), edit("b"), edit("c")];
        assert_eq!(sync.next_step(), Some(Step::Edit { version: 2, edits }));
        assert_eq!(sync.sent_version(), Some(2));
        assert_eq!(sync.next_step(), None);
    }

    #[test]
    fn a_save_goes_after_the_edits_before_it() {
        let mut sync = opened();
        sync.edited([edit("a")]);
        sync.saved();
        assert!(matches!(sync.next_step(), Some(Step::Edit { .. })));
        assert_eq!(sync.next_step(), Some(Step::Save));
        assert_eq!(sync.next_step(), None);
    }

    #[test]
    fn a_text_that_opens_again_leaves_its_old_edits_out() {
        let mut sync = opened();
        sync.edited([edit("a")]);
        sync.open_again();
        assert_eq!(sync.next_step(), Some(Step::Open { version: 2 }));
        assert_eq!(sync.next_step(), None);
    }

    #[test]
    fn a_refused_text_waits_until_you_try_again() {
        let mut sync = opened();
        sync.refused();
        sync.edited([edit("a")]);
        assert_eq!(sync.next_step(), None);
        sync.try_a_refused_text_again();
        assert_eq!(sync.next_step(), Some(Step::Open { version: 2 }));
    }

    #[test]
    fn a_text_closes_once_and_can_come_back() {
        let mut sync = opened();
        sync.close();
        assert_eq!(sync.next_step(), Some(Step::Close));
        assert_eq!(sync.next_step(), None);
        sync.open_again();
        assert_eq!(sync.next_step(), Some(Step::Open { version: 2 }));
    }
}
