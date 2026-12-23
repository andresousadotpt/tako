use std::path::PathBuf;
use std::time::{Duration, Instant};

use tako_protocol::file::{FileWithText, UnreadFolder};

use super::Outcome;
use crate::error::without_code;

const BETWEEN_TWO: Duration = Duration::from_millis(50);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Told {
    pub files: Vec<FileWithText>,
    pub searching: Vec<PathBuf>,
    pub failed: Vec<UnreadFolder>,
    pub cut_short: bool,
    pub done: bool,
}

pub struct Report<Tell> {
    tell: Tell,
    folders: Vec<PathBuf>,
    ended: usize,
    files: Vec<FileWithText>,
    failed: Vec<UnreadFolder>,
    lines_left: usize,
    is_cut_short: bool,
    has_news: bool,
    told: bool,
    last: Instant,
}

impl<Tell: FnMut(Told)> Report<Tell> {
    pub fn new(folders: Vec<PathBuf>, most: usize, tell: Tell) -> Report<Tell> {
        Report {
            tell,
            folders,
            ended: 0,
            files: Vec::new(),
            failed: Vec::new(),
            lines_left: most,
            is_cut_short: false,
            has_news: true,
            told: false,
            last: Instant::now(),
        }
    }

    pub fn is_full(&self) -> bool {
        self.is_cut_short
    }

    pub fn add(&mut self, outcome: Outcome) {
        match outcome {
            Outcome::Nothing => return,
            Outcome::Found(file) => self.add_file(file),
            Outcome::Ended(folder) => self.ended = folder + 1,
            Outcome::CantRead(folder, error) => {
                self.ended = folder + 1;
                self.failed.push(UnreadFolder {
                    folder: self.folders[folder].clone(),
                    reason: without_code(&error).to_lowercase(),
                });
            }
        }
        self.has_news = true;
    }

    fn add_file(&mut self, mut file: FileWithText) {
        let is_yours = file.matches.is_empty();
        if file.matches.len() > self.lines_left {
            file.matches.truncate(self.lines_left);
            self.is_cut_short = true;
        }
        self.lines_left -= file.matches.len();
        if is_yours || !file.matches.is_empty() {
            self.files.push(file);
        }
    }

    pub fn tell_if_due(&mut self) {
        let has_the_first_match = !self.told && !self.files.is_empty();
        let is_due = has_the_first_match || self.last.elapsed() >= BETWEEN_TWO;
        if is_due && self.has_news {
            self.tell(false);
        }
    }

    pub fn finish(mut self) {
        self.tell(true);
    }

    fn tell(&mut self, done: bool) {
        let searching = if done {
            Vec::new()
        } else {
            self.folders[self.ended..].to_vec()
        };
        (self.tell)(Told {
            files: std::mem::take(&mut self.files),
            searching,
            failed: std::mem::take(&mut self.failed),
            cut_short: self.is_cut_short,
            done,
        });
        self.has_news = false;
        self.told = true;
        self.last = Instant::now();
    }
}
