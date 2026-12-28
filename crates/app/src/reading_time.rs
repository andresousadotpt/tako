use std::collections::{HashMap, HashSet};
use std::mem;
use std::time::Duration;

use gpui::{App, Context, Render, Task, Window};
use tako_protocol::learner::LearnerReadParams;
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;

const BETWEEN_TWO_LOOKS: Duration = Duration::from_secs(1);
const LINES_YOU_READ_IN_A_SECOND: u32 = 5;
const FEWEST_SECONDS: u32 = 3;
const MOST_SECONDS: u32 = 30;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FileText {
    pub session: SessionId,
    pub repo: RepoId,
    pub path: String,
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OnScreen {
    pub text: FileText,
    pub lines: u32,
}

#[derive(Default)]
pub struct ReadingTime {
    seconds: HashMap<FileText, u32>,
    read: HashSet<FileText>,
    was_drawn: bool,
    counting: Option<Task<()>>,
}

pub trait ShowsFiles: Render {
    fn reading_time(&mut self) -> &mut ReadingTime;
    fn files_on_screen(&self, cx: &App) -> Vec<OnScreen>;
    fn say_you_read(&self, file: LearnerReadParams, cx: &mut Context<Self>);
}

impl OnScreen {
    fn seconds_to_read(&self) -> u32 {
        self.lines
            .div_ceil(LINES_YOU_READ_IN_A_SECOND)
            .clamp(FEWEST_SECONDS, MOST_SECONDS)
    }
}

impl ReadingTime {
    fn add_a_second(&mut self, files: &[OnScreen]) -> Vec<FileText> {
        let mut just_read = Vec::new();
        for file in files.iter().filter(|file| !self.read.contains(&file.text)) {
            let seconds = self.seconds.entry(file.text.clone()).or_default();
            *seconds += 1;
            if *seconds >= file.seconds_to_read() {
                just_read.push(file.text.clone());
            }
        }
        for text in &just_read {
            self.seconds.remove(text);
            self.read.insert(text.clone());
        }
        just_read
    }

    fn has_read(&self, files: &[OnScreen]) -> bool {
        files.iter().all(|file| self.read.contains(&file.text))
    }
}

pub fn count_while_drawn<V: ShowsFiles>(view: &mut V, window: &Window, cx: &mut Context<V>) {
    let time = view.reading_time();
    time.was_drawn = true;
    if time.counting.is_some() || !window.is_window_active() {
        return;
    }
    time.counting = Some(cx.spawn_in(window, async move |view, cx| {
        loop {
            cx.background_executor().timer(BETWEEN_TWO_LOOKS).await;
            let goes_on = view.update_in(cx, count_a_second);
            if !goes_on.unwrap_or(false) {
                return;
            }
        }
    }));
}

fn count_a_second<V: ShowsFiles>(view: &mut V, window: &mut Window, cx: &mut Context<V>) -> bool {
    let was_drawn = mem::take(&mut view.reading_time().was_drawn);
    let files = if was_drawn && window.is_window_active() {
        view.files_on_screen(cx)
    } else {
        Vec::new()
    };
    for text in view.reading_time().add_a_second(&files) {
        let file = LearnerReadParams {
            session: text.session,
            repo: text.repo,
            path: text.path,
        };
        view.say_you_read(file, cx);
    }
    let goes_on = !view.reading_time().has_read(&files);
    if goes_on {
        cx.notify();
    } else {
        view.reading_time().counting = None;
    }
    goes_on
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(lines: u32) -> OnScreen {
        OnScreen {
            text: FileText {
                session: SessionId("api".to_string()),
                repo: RepoId("github.com/acme/api".to_string()),
                path: "src/client.rs".to_string(),
                version: "1".to_string(),
            },
            lines,
        }
    }

    #[test]
    fn a_second_counts_for_five_lines_from_3_to_30() {
        for (lines, seconds) in [(0, 3), (15, 3), (16, 4), (50, 10), (150, 30), (9000, 30)] {
            assert_eq!(file(lines).seconds_to_read(), seconds, "{lines}");
        }
    }

    #[test]
    fn a_text_is_read_once_and_a_new_version_starts_again() {
        let mut time = ReadingTime::default();
        let first = [file(5)];
        let read: Vec<usize> = (0..5).map(|_| time.add_a_second(&first).len()).collect();
        assert_eq!(read, [0, 0, 1, 0, 0]);
        assert!(time.has_read(&first));
        let mut next = file(5);
        next.text.version = "2".to_string();
        assert!(!time.has_read(&[next.clone()]));
        assert!(time.add_a_second(&[next]).is_empty());
    }
}
