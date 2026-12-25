use tako_protocol::folder::{NotPutBack, PutBack, WhyNotPutBack, YourChangesData};
use tako_terminal::visible;

pub const UNDO: &str = "Undo";
pub const UNDO_ALL: &str = "Undo all";
pub const REDO: &str = "Redo";
pub const KEEP_IT: &str = "Keep it";
pub const KEEP_THEM: &str = "Keep them";
pub const CLOSE: &str = "Close";

const MOST_NAMED: usize = 5;

pub fn question(path: Option<&str>) -> String {
    match path {
        Some(path) => format!("Undo {}?", visible(path)),
        None => "Undo all?".to_string(),
    }
}

pub fn you_changed(yours: &YourChangesData, path: Option<&str>) -> String {
    let count = yours.count();
    let is_one = count == 1;
    let what = match (is_one, path) {
        (true, Some(_)) => "it".to_string(),
        (true, None) => "1 file".to_string(),
        (false, _) => format!("{count} files"),
    };
    let after = yours.after.as_ref().map(|arm| format!(" after {arm}"));
    let after = after.unwrap_or_default();
    let change = your_change(is_one);
    format!("You changed {what}{after}. Undo also takes back your {change}.")
}

pub fn lose(yours: &YourChangesData) -> String {
    format!("Undo and lose my {}", your_change(yours.count() == 1))
}

fn your_change(is_one: bool) -> &'static str {
    if is_one { "change" } else { "changes" }
}

pub fn more_files(more: u32) -> String {
    let files = if more == 1 { "file" } else { "files" };
    format!("and {more} more {files}")
}

pub fn not_put_back(done: &PutBack) -> Option<Vec<String>> {
    let count = done.not_put_back.len() + done.more_not_put_back as usize;
    if count == 0 {
        return None;
    }
    let files = if count == 1 { "file" } else { "files" };
    let mut lines = vec![format!("tako didn't put back {count} {files}:")];
    let named = done.not_put_back.iter().take(MOST_NAMED);
    lines.extend(named.map(name_and_why));
    let more = u32::try_from(count.saturating_sub(MOST_NAMED)).unwrap_or(u32::MAX);
    if more > 0 {
        lines.push(more_files(more));
    }
    Some(lines)
}

fn name_and_why(one: &NotPutBack) -> String {
    let path = visible(&one.path);
    let why = match &one.why {
        WhyNotPutBack::ChangedAgain => "it just changed again".to_string(),
        WhyNotPutBack::InTheWay { what } if *what == one.path => {
            "another file has its name now".to_string()
        }
        WhyNotPutBack::InTheWay { what } => format!("{} is in the way", visible(what)),
        WhyNotPutBack::NoCopy => "tako has no copy of it".to_string(),
        WhyNotPutBack::Failed { message } => message.clone(),
    };
    format!("{path}: {why}")
}

#[cfg(test)]
mod tests {
    use tako_protocol::arm::ArmId;

    use super::*;

    fn yours(files: &[&str], more_files: u32) -> YourChangesData {
        YourChangesData {
            files: files.iter().map(ToString::to_string).collect(),
            more_files,
            after: Some(ArmId("writer-1".to_string())),
            revision: None,
        }
    }

    #[test]
    fn asks_about_one_file_or_all() {
        let one = yours(&["src/lifetimes.rs"], 0);
        let path = Some("src/lifetimes.rs");
        assert_eq!(question(path), "Undo src/lifetimes.rs?");
        assert_eq!(
            you_changed(&one, path),
            "You changed it after writer-1. Undo also takes back your change."
        );
        assert_eq!(lose(&one), "Undo and lose my change");
        assert_eq!(question(None), "Undo all?");
        assert_eq!(
            you_changed(&one, None),
            "You changed 1 file after writer-1. Undo also takes back your change."
        );
        let many = yours(&["a.rs", "b.rs"], 3);
        assert_eq!(
            you_changed(&many, None),
            "You changed 5 files after writer-1. Undo also takes back your changes."
        );
        assert_eq!(lose(&many), "Undo and lose my changes");
    }

    #[test]
    fn names_the_files_that_didnt_come_back() {
        assert_eq!(not_put_back(&PutBack::default()), None);
        let one = |path: &str, why| NotPutBack {
            path: path.to_string(),
            why,
        };
        let in_the_way = |what: &str| WhyNotPutBack::InTheWay {
            what: what.to_string(),
        };
        let failed = WhyNotPutBack::Failed {
            message: "Permission denied".to_string(),
        };
        let done = PutBack {
            not_put_back: vec![
                one("a.md", WhyNotPutBack::ChangedAgain),
                one("b.md", in_the_way("b.md")),
                one("lib/c.md", in_the_way("lib")),
                one("d.md", WhyNotPutBack::NoCopy),
                one("e.md", failed),
                one("f.md", WhyNotPutBack::NoCopy),
            ],
            more_not_put_back: 1,
            ..PutBack::default()
        };
        assert_eq!(
            not_put_back(&done).unwrap(),
            [
                "tako didn't put back 7 files:",
                "a.md: it just changed again",
                "b.md: another file has its name now",
                "lib/c.md: lib is in the way",
                "d.md: tako has no copy of it",
                "e.md: Permission denied",
                "and 2 more files",
            ]
        );
    }
}
