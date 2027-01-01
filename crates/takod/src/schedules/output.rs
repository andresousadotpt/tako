use std::collections::VecDeque;
use std::fs::File;
use std::io::Write;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::plain_output::plain;

const START_KEPT: usize = 512 * 1024;
const END_KEPT: usize = 512 * 1024;
const MOST_HELD_BACK: usize = 256 * 1024;
const KEY_STARTS: &str = "-----BEGIN";
const KEY_ENDS: &str = "-----END";
const TOO_LONG: &str = "tako left out a line that is over 256 KB\n";

pub struct Output {
    kept: KeptEnd,
    file: Option<File>,
    room_at_the_start: usize,
    held_back: Vec<u8>,
    skips_to_the_next_line: bool,
    known_values: Arc<[String]>,
    has_lost_some: bool,
}

#[derive(Clone, Default)]
pub struct KeptEnd(Arc<Mutex<End>>);

#[derive(Default)]
struct End {
    lines: VecDeque<String>,
    bytes: usize,
    left_out: usize,
}

impl Output {
    pub fn new(file: Option<File>, known_values: Arc<[String]>) -> Output {
        Output {
            kept: KeptEnd::default(),
            has_lost_some: file.is_none(),
            file,
            room_at_the_start: START_KEPT,
            held_back: Vec::new(),
            skips_to_the_next_line: false,
            known_values,
        }
    }

    pub fn end(&self) -> KeptEnd {
        self.kept.clone()
    }

    pub fn push(&mut self, bytes: &[u8]) {
        let bytes = self.without_a_skipped_line(bytes);
        self.held_back.extend_from_slice(bytes);
        let safe = safe_to_redact(&self.held_back);
        let whole: Vec<u8> = self.held_back.drain(..safe).collect();
        self.write_redacted(&whole);
        if self.held_back.len() > MOST_HELD_BACK {
            self.held_back.clear();
            self.skips_to_the_next_line = true;
            self.write(TOO_LONG);
        }
    }

    pub fn push_line(&mut self, line: &str) {
        self.flush();
        self.write_redacted(format!("{line}\n").as_bytes());
    }

    pub fn finish(mut self) -> bool {
        self.flush();
        let end = self.kept.text();
        self.write_to_the_file(&end);
        self.has_lost_some
    }

    fn flush(&mut self) {
        let mut rest = std::mem::take(&mut self.held_back);
        if !rest.is_empty() && !rest.ends_with(b"\n") {
            rest.push(b'\n');
        }
        self.write_redacted(&rest);
    }

    fn without_a_skipped_line<'b>(&mut self, bytes: &'b [u8]) -> &'b [u8] {
        if !self.skips_to_the_next_line {
            return bytes;
        }
        match bytes.iter().position(|byte| *byte == b'\n') {
            Some(end) => {
                self.skips_to_the_next_line = false;
                &bytes[end + 1..]
            }
            None => &[],
        }
    }

    fn write_redacted(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        let text = plain(&String::from_utf8_lossy(bytes));
        self.write(&tako_redact::redact(&text, &self.known_values));
    }

    fn write(&mut self, text: &str) {
        if text.len() <= self.room_at_the_start {
            self.room_at_the_start -= text.len();
            self.write_to_the_file(text);
        } else {
            self.room_at_the_start = 0;
            self.kept.push(text);
        }
    }

    fn write_to_the_file(&mut self, text: &str) {
        let Some(file) = &mut self.file else {
            return;
        };
        if let Err(error) = file.write_all(text.as_bytes()) {
            tracing::error!(%error, "can't keep the output of a schedule");
            self.has_lost_some = true;
            self.file = None;
        }
    }
}

impl KeptEnd {
    pub fn text(&self) -> String {
        let end = self.end();
        let mut text = String::with_capacity(end.bytes);
        match end.left_out {
            0 => {}
            1 => text.push_str("tako left out 1 line here\n"),
            count => text.push_str(&format!("tako left out {count} lines here\n")),
        }
        text.extend(end.lines.iter().map(String::as_str));
        text
    }

    fn push(&self, text: &str) {
        let mut end = self.end();
        for line in text.split_inclusive('\n') {
            end.bytes += line.len();
            end.lines.push_back(line.to_string());
        }
        while end.bytes > END_KEPT
            && let Some(oldest) = end.lines.pop_front()
        {
            end.bytes -= oldest.len();
            end.left_out += 1;
        }
    }

    fn end(&self) -> MutexGuard<'_, End> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn safe_to_redact(bytes: &[u8]) -> usize {
    let whole_lines = end_of_last_line(bytes);
    let open_key = last(&bytes[..whole_lines], KEY_STARTS)
        .filter(|start| last(&bytes[*start..whole_lines], KEY_ENDS).is_none());
    match open_key {
        Some(start) => end_of_last_line(&bytes[..start]),
        None => whole_lines,
    }
}

fn end_of_last_line(bytes: &[u8]) -> usize {
    let last = bytes.iter().rposition(|byte| *byte == b'\n');
    last.map_or(0, |last| last + 1)
}

fn last(bytes: &[u8], wanted: &str) -> Option<usize> {
    bytes
        .windows(wanted.len())
        .rposition(|window| window == wanted.as_bytes())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use tako_testkit::sample;

    use super::*;

    struct Setup {
        folder: tempfile::TempDir,
    }

    impl Setup {
        fn new() -> Setup {
            Setup {
                folder: tempfile::tempdir().unwrap(),
            }
        }

        fn path(&self) -> PathBuf {
            self.folder.path().join("run.log")
        }

        fn output(&self, known_values: &[&str]) -> Output {
            let known_values: Vec<String> = known_values.iter().map(ToString::to_string).collect();
            let file = File::create(self.path()).unwrap();
            Output::new(Some(file), known_values.into())
        }

        fn text(&self) -> String {
            fs::read_to_string(self.path()).unwrap()
        }
    }

    #[test]
    fn a_secret_that_comes_in_two_parts_never_reaches_the_file() {
        let setup = Setup::new();
        let mut output = setup.output(&["hunter2"]);
        output.push(b"before\nthe key is hun");
        assert_eq!(setup.text(), "before\n");
        output.push(b"ter2 here\nlast");
        assert_eq!(setup.text(), "before\nthe key is [REDACTED] here\n");
        assert!(!output.finish());
        assert_eq!(setup.text(), "before\nthe key is [REDACTED] here\nlast\n");
    }

    #[test]
    fn a_private_key_waits_for_its_last_line() {
        let setup = Setup::new();
        let mut output = setup.output(&[]);
        let key = sample::private_key_block();
        let body = key.lines().nth(2).unwrap().to_string();
        for line in key.split_inclusive('\n') {
            output.push(line.as_bytes());
        }
        output.push(b"\nafter\n");
        output.finish();
        assert!(!setup.text().contains(&body));
        assert!(setup.text().ends_with("after\n"), "{}", setup.text());
    }

    #[test]
    fn a_long_log_keeps_its_start_and_its_end() {
        let setup = Setup::new();
        let mut output = setup.output(&[]);
        for line in 0..40_000 {
            output.push(format!("line {line} {}\n", "x".repeat(40)).as_bytes());
        }
        let end = output.end().text();
        assert!(end.starts_with("tako left out "), "{}", &end[..40]);
        output.finish();
        let text = setup.text();
        assert!(text.len() <= START_KEPT + END_KEPT + 100);
        assert!(text.starts_with("line 0 "));
        assert!(text.contains("lines here\n"));
        assert!(text.lines().last().unwrap().starts_with("line 39999 "));
    }

    #[test]
    fn a_line_with_no_end_takes_little_memory() {
        let setup = Setup::new();
        let mut output = setup.output(&[]);
        for _ in 0..1000 {
            output.push(&[b'y'; 4096]);
            assert!(output.held_back.len() <= MOST_HELD_BACK);
        }
        output.push(b"yy\nthe end\n");
        output.finish();
        assert_eq!(setup.text(), format!("{TOO_LONG}the end\n"));
    }

    #[test]
    fn with_no_file_the_output_is_lost_and_the_run_says_so() {
        let mut output = Output::new(None, Arc::from([]));
        output.push(b"hello\n");
        assert!(output.finish());
    }
}
