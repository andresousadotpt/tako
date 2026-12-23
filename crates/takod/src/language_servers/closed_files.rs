use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use lsp_types::PublishDiagnosticsParams;
use tako_protocol::language_server::{MAX_PROBLEMS_IN_CLOSED_FILES, Problem};
use tokio::sync::mpsc;

use super::answers::{file_path, problems, text_on_disk};
use super::client::Event;

#[derive(Debug)]
pub struct ClosedFile {
    pub path: PathBuf,
    pub problems: Vec<Problem>,
}

pub struct ClosedFiles {
    found: mpsc::UnboundedSender<PublishDiagnosticsParams>,
}

impl ClosedFiles {
    pub fn new(events: mpsc::UnboundedSender<Event>) -> ClosedFiles {
        let (found, to_read) = mpsc::unbounded_channel();
        tokio::spawn(read_in_order(to_read, events));
        ClosedFiles { found }
    }

    pub fn read(&self, published: PublishDiagnosticsParams) {
        let _ = self.found.send(published);
    }
}

async fn read_in_order(
    mut to_read: mpsc::UnboundedReceiver<PublishDiagnosticsParams>,
    events: mpsc::UnboundedSender<Event>,
) {
    while let Some(published) = to_read.recv().await {
        let reading = tokio::task::spawn_blocking(move || with_the_text_on_disk(published));
        if let Ok(Some(file)) = reading.await {
            let _ = events.send(Event::ProblemsInAClosedFile(file));
        }
    }
}

fn with_the_text_on_disk(published: PublishDiagnosticsParams) -> Option<ClosedFile> {
    let path = file_path(&published.uri)?;
    let problems = if published.diagnostics.is_empty() {
        Vec::new()
    } else {
        problems(published.diagnostics, &text_on_disk(&path))
    };
    Some(ClosedFile { path, problems })
}

struct Sent {
    problems: usize,
    is_open: bool,
}

#[derive(Default)]
pub struct WithProblems {
    files: BTreeMap<PathBuf, Sent>,
}

impl WithProblems {
    pub fn sent_for_an_open_file(&mut self, file: PathBuf, problems: usize) {
        self.sent(file, problems, true);
    }

    pub fn add_a_closed_file(
        &mut self,
        file: &Path,
        mut problems: Vec<Problem>,
    ) -> Option<Vec<Problem>> {
        problems.truncate(self.room_for(file));
        if problems.is_empty() && !self.files.contains_key(file) {
            return None;
        }
        self.sent(file.to_path_buf(), problems.len(), false);
        Some(problems)
    }

    fn sent(&mut self, file: PathBuf, problems: usize, is_open: bool) {
        if problems == 0 {
            self.files.remove(&file);
        } else {
            self.files.insert(file, Sent { problems, is_open });
        }
    }

    pub fn opened(&mut self, file: &Path) {
        if let Some(sent) = self.files.get_mut(file) {
            sent.is_open = true;
        }
    }

    pub fn closed(&mut self, file: &Path) {
        if let Some(sent) = self.files.get_mut(file) {
            sent.is_open = false;
        }
    }

    pub fn forget(&mut self, file: &Path) {
        self.files.remove(file);
    }

    fn room_for(&self, file: &Path) -> usize {
        let others = self.files.iter();
        let others = others.filter(|(other, sent)| !sent.is_open && *other != file);
        let taken: usize = others.map(|(_, sent)| sent.problems).sum();
        MAX_PROBLEMS_IN_CLOSED_FILES.saturating_sub(taken)
    }

    pub fn take(&mut self) -> Vec<PathBuf> {
        std::mem::take(&mut self.files).into_keys().collect()
    }
}

#[cfg(test)]
mod tests {
    use lsp_types::Diagnostic;

    use super::*;

    const LIMIT: usize = MAX_PROBLEMS_IN_CLOSED_FILES;

    fn some_problems(count: usize) -> Vec<Problem> {
        let one = problems(vec![Diagnostic::default()], "").remove(0);
        vec![one; count]
    }

    #[test]
    fn only_the_other_closed_files_take_room() {
        let mut files = WithProblems::default();
        let (a, b) = (Path::new("/a.rs"), Path::new("/b.rs"));
        files.add_a_closed_file(a, some_problems(900));
        files.sent_for_an_open_file(b.to_path_buf(), 700);
        assert_eq!((files.room_for(a), files.room_for(b)), (LIMIT, LIMIT - 900));
        files.opened(a);
        assert_eq!(files.room_for(b), LIMIT);
        files.closed(a);
        files.closed(b);
        assert_eq!(files.room_for(Path::new("/c.rs")), LIMIT - 1_600);
    }

    #[test]
    fn closed_files_send_no_more_than_the_limit() {
        let mut files = WithProblems::default();
        let mut sent = |file: &str, count: usize| {
            let problems = files.add_a_closed_file(Path::new(file), some_problems(count));
            problems.map(|problems| problems.len())
        };
        assert_eq!(sent("/a.rs", LIMIT - 10), Some(LIMIT - 10));
        assert_eq!(sent("/b.rs", 11), Some(10));
        assert_eq!(sent("/c.rs", 1), None);
        assert_eq!(sent("/a.rs", 0), Some(0));
        assert_eq!(sent("/c.rs", 1), Some(1));
    }

    #[test]
    fn a_file_with_no_problems_left_is_forgotten() {
        let mut files = WithProblems::default();
        let file = PathBuf::from("/a.rs");
        assert_eq!(files.add_a_closed_file(&file, Vec::new()), None);
        files.add_a_closed_file(&file, some_problems(1));
        let none_left = files.add_a_closed_file(&file, Vec::new());
        assert_eq!(none_left, Some(Vec::new()));
        assert_eq!(files.take(), Vec::<PathBuf>::new());
        files.sent_for_an_open_file(file.clone(), 2);
        assert_eq!(files.take(), [file]);
        assert_eq!(files.take(), Vec::<PathBuf>::new());
    }
}
