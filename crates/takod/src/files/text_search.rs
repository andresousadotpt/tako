mod report;
mod steps;

use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use tako_platform::files::{Access, Folder};
use tako_protocol::file::{FileWithText, LineWithText};
use tako_protocol::language_server::TextPlace;
use tako_protocol::storage::RepoId;
use tako_search::text::{FoundLine, TextFinder, TextPattern};

pub use crate::index::walk::IgnoreRules;
use report::Report;
pub use report::Told;
use steps::{Step, steps};

const BIGGEST_FILE: u64 = 20 * 1024 * 1024;
const MOST_THREADS: usize = 4;
const FILES_AHEAD: usize = 128;
const LOOK_UP: Duration = Duration::from_millis(10);

pub struct TextSearch {
    pub pattern: TextPattern,
    pub folders: Vec<SearchedFolder>,
    pub skip: HashSet<PathBuf>,
    pub most: usize,
}

#[derive(Debug, Clone)]
pub struct SearchedFolder {
    pub folder: PathBuf,
    pub repo: Option<RepoId>,
    pub rules: IgnoreRules,
}

enum Outcome {
    Nothing,
    Found(FileWithText),
    Ended(usize),
    CantRead(usize, io::Error),
}

struct Queue<Steps> {
    steps: Steps,
    in_order: SyncSender<Receiver<Outcome>>,
}

impl<Steps: Iterator<Item = Step>> Queue<Steps> {
    fn next(&mut self) -> Option<(Step, SyncSender<Outcome>)> {
        let step = self.steps.next()?;
        let (answer, answered) = sync_channel(1);
        self.in_order.send(answered).ok()?;
        Some((step, answer))
    }
}

impl TextSearch {
    pub fn run(self, is_wanted: impl Fn() -> bool + Sync, tell: impl FnMut(Told)) {
        let folders: Vec<PathBuf> = self.folders.iter().map(|one| one.folder.clone()).collect();
        let (in_order, answers) = sync_channel(FILES_AHEAD);
        let queue = Mutex::new(Some(Queue {
            steps: steps(&self.folders),
            in_order,
        }));
        thread::scope(|scope| {
            for _ in 0..threads() {
                scope.spawn(|| {
                    let mut finder = self.pattern.finder();
                    while let Some((step, answer)) = next_of(&queue, &is_wanted) {
                        let _ = answer.send(self.take(step, &mut finder));
                    }
                });
            }
            let report = Report::new(folders.clone(), self.most, tell);
            tell_in_order(answers, report, &is_wanted);
        });
    }

    fn take(&self, step: Step, finder: &mut TextFinder) -> Outcome {
        match step {
            Step::Ended(folder) => Outcome::Ended(folder),
            Step::CantRead(folder, error) => Outcome::CantRead(folder, error),
            Step::File(file) => {
                let is_yours = self.skip.contains(&file.real_path);
                let matches = if is_yours {
                    Vec::new()
                } else {
                    lines_in(&file.real_path, finder, self.most + 1).unwrap_or_default()
                };
                if matches.is_empty() && !is_yours {
                    return Outcome::Nothing;
                }
                let searched = &self.folders[file.folder];
                Outcome::Found(FileWithText {
                    folder: searched.folder.clone(),
                    path: file.path,
                    repo: searched.repo.clone(),
                    matches,
                })
            }
        }
    }
}

fn threads() -> usize {
    let cores = thread::available_parallelism().map_or(1, usize::from);
    cores.min(MOST_THREADS)
}

fn next_of<Steps: Iterator<Item = Step>>(
    queue: &Mutex<Option<Queue<Steps>>>,
    is_wanted: &impl Fn() -> bool,
) -> Option<(Step, SyncSender<Outcome>)> {
    let mut queue = queue.lock().unwrap_or_else(PoisonError::into_inner);
    let next = queue
        .as_mut()
        .filter(|_| is_wanted())
        .and_then(|queue| queue.next());
    if next.is_none() {
        *queue = None;
    }
    next
}

fn tell_in_order(
    answers: Receiver<Receiver<Outcome>>,
    mut report: Report<impl FnMut(Told)>,
    is_wanted: &impl Fn() -> bool,
) {
    let mut waits_for: Option<Receiver<Outcome>> = None;
    while !report.is_full() {
        if !is_wanted() {
            return;
        }
        match &waits_for {
            None => match answers.recv_timeout(LOOK_UP) {
                Ok(next) => waits_for = Some(next),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            },
            Some(answer) => match answer.recv_timeout(LOOK_UP) {
                Ok(outcome) => {
                    report.add(outcome);
                    waits_for = None;
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => waits_for = None,
            },
        }
        report.tell_if_due();
    }
    if is_wanted() {
        report.finish();
    }
}

fn lines_in(path: &Path, finder: &mut TextFinder, most: usize) -> io::Result<Vec<LineWithText>> {
    let file = open_without_links(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.len() > BIGGEST_FILE {
        return Ok(Vec::new());
    }
    let lines = finder.lines_in(file, most)?;
    Ok(lines.into_iter().map(shown).collect())
}

fn open_without_links(path: &Path) -> io::Result<File> {
    let parent = path.parent().unwrap_or(path);
    let name = path.file_name().unwrap_or(OsStr::new(""));
    Folder::open(parent)?.open_file(name, Access::Read)
}

fn shown(line: FoundLine) -> LineWithText {
    let at = TextPlace {
        line: line.line,
        column: line.column,
    };
    LineWithText::new(at, line.text, line.spans)
}

#[cfg(test)]
mod tests;
