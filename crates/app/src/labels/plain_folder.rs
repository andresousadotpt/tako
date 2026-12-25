use jiff::Timestamp;
use jiff::tz::TimeZone;
use tako_protocol::worktree::{LeftOut, Since, WhyLeftOut};
use tako_terminal::visible;

use super::{hours_and_minutes, how_long_ago};
use crate::editor::file_size;

pub const FOLDER_GONE: &str = "The folder is gone.";
pub const NO_CHANGES: &str = "No changes";

const TODAY: &str = "today";
const MOST_NAMED: usize = 5;

#[derive(Debug, Clone, Copy)]
pub struct Clock<'a> {
    pub now: Timestamp,
    pub zone: &'a TimeZone,
}

impl Clock<'_> {
    fn when(self, at: &str) -> String {
        let Ok(at) = at.parse::<Timestamp>() else {
            return format!("at {at}");
        };
        let time = hours_and_minutes(at, self.zone);
        match how_long_ago(at, self.now, self.zone) {
            day if day == TODAY => format!("at {time}"),
            day => format!("{day} at {time}"),
        }
    }
}

pub fn since(since: &Since, folder: Option<&str>, clock: Clock) -> String {
    let when = clock.when(&since.at);
    if since.started_again {
        let of_which = folder.map(|folder| format!(" of {folder}"));
        let of_which = of_which.unwrap_or_default();
        return format!("tako's copies{of_which} broke, so this starts {when}");
    }
    let in_which = folder.map(|folder| format!(" in {folder}"));
    let in_which = in_which.unwrap_or_default();
    format!("Since {} started{in_which}, {when}", since.arm)
}

pub fn as_it_was(folder: &str, since: &Since, clock: Clock) -> String {
    format!("{folder} is as it was {}.", clock.when(&since.at))
}

pub fn doesnt_copy(left_out: &[LeftOut], more: u32) -> String {
    let is_a_folder = |one: &&LeftOut| one.why == WhyLeftOut::RepoOfItsOwn;
    let folders = left_out.iter().filter(is_a_folder).count();
    let count = left_out.len() + more as usize;
    let what = match (count, folders) {
        (1, 0) => "1 file".to_string(),
        (_, 0) => format!("{count} files"),
        (1, _) => "1 folder".to_string(),
        (_, folders) if folders == count => format!("{count} folders"),
        _ => format!("{count} files and folders"),
    };
    let to_what = if count == 1 { "it" } else { "them" };
    format!("tako doesn't copy {what} here, so it can't show or undo a change to {to_what}:")
}

pub fn names_and_why(left_out: &[LeftOut], more: u32) -> String {
    let shown = left_out.len().min(MOST_NAMED);
    let hidden = u32::try_from(left_out.len() - shown).unwrap_or(u32::MAX);
    let more = more.saturating_add(hidden);
    let mut named: Vec<String> = left_out[..shown].iter().map(name_and_why).collect();
    if more > 0 {
        named.push(format!("{more} more"));
    }
    match named.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [one, other] => format!("{one} and {other}"),
        [first @ .., last] => format!("{}, and {last}", first.join(", ")),
    }
}

fn name_and_why(one: &LeftOut) -> String {
    let why = match one.why {
        WhyLeftOut::TooLarge { bytes } => file_size(bytes).replace(".0 MB", " MB"),
        WhyLeftOut::OftenHoldsSecrets => "often holds secrets".to_string(),
        WhyLeftOut::RepoOfItsOwn => "a repo of its own".to_string(),
        WhyLeftOut::CantRead => "tako can't read it".to_string(),
    };
    format!("{} ({why})", visible(&one.path))
}

#[cfg(test)]
mod tests {
    use tako_protocol::arm::ArmId;

    use super::*;

    const MB: u64 = 1024 * 1024;
    static UTC: TimeZone = TimeZone::UTC;

    fn clock(now: &str) -> Clock<'static> {
        Clock {
            now: now.parse().unwrap(),
            zone: &UTC,
        }
    }

    fn started(started_again: bool) -> Since {
        Since {
            arm: ArmId("writer-1".to_string()),
            at: "2026-12-25T14:02:00Z".to_string(),
            started_again,
        }
    }

    fn left_out(path: &str, why: WhyLeftOut) -> LeftOut {
        LeftOut {
            path: path.to_string(),
            why,
        }
    }

    #[test]
    fn says_who_started_and_when() {
        let today = clock("2026-12-25T18:00:00Z");
        assert_eq!(
            since(&started(false), None, today),
            "Since writer-1 started, at 14:02"
        );
        assert_eq!(
            since(&started(false), Some("course"), today),
            "Since writer-1 started in course, at 14:02"
        );
        assert_eq!(
            as_it_was("course", &started(false), today),
            "course is as it was at 14:02."
        );
        let tomorrow = clock("2026-12-26T08:00:00Z");
        assert_eq!(
            since(&started(false), None, tomorrow),
            "Since writer-1 started, yesterday at 14:02"
        );
    }

    #[test]
    fn says_when_the_copies_started_again() {
        let today = clock("2026-12-25T18:00:00Z");
        assert_eq!(
            since(&started(true), None, today),
            "tako's copies broke, so this starts at 14:02"
        );
        assert_eq!(
            since(&started(true), Some("course"), today),
            "tako's copies of course broke, so this starts at 14:02"
        );
    }

    #[test]
    fn names_each_file_tako_doesnt_copy_and_says_why() {
        let two = [
            left_out(".env", WhyLeftOut::OftenHoldsSecrets),
            left_out("data/words.bin", WhyLeftOut::TooLarge { bytes: 12 * MB }),
        ];
        assert_eq!(
            doesnt_copy(&two, 0),
            "tako doesn't copy 2 files here, so it can't show or undo a change to them:"
        );
        assert_eq!(
            names_and_why(&two, 0),
            ".env (often holds secrets) and data/words.bin (12 MB)"
        );
        assert_eq!(
            doesnt_copy(&two[..1], 0),
            "tako doesn't copy 1 file here, so it can't show or undo a change to it:"
        );
        assert_eq!(
            names_and_why(&two, 3),
            ".env (often holds secrets), data/words.bin (12 MB), and 3 more"
        );
    }

    #[test]
    fn a_repo_of_its_own_is_a_folder() {
        let old = left_out("old", WhyLeftOut::RepoOfItsOwn);
        let env = left_out(".env", WhyLeftOut::OftenHoldsSecrets);
        let starts = |left_out: &[LeftOut], start: &str| {
            let text = doesnt_copy(left_out, 0);
            assert!(text.starts_with(start), "{text}");
        };
        starts(
            std::slice::from_ref(&old),
            "tako doesn't copy 1 folder here",
        );
        starts(&[env, old], "tako doesn't copy 2 files and folders here");
    }

    #[test]
    fn a_long_list_names_the_first_ones() {
        let many: Vec<LeftOut> = (0..8)
            .map(|number| left_out(&format!("{number}.md"), WhyLeftOut::CantRead))
            .collect();
        let text = names_and_why(&many, 0);
        assert!(
            text.ends_with("4.md (tako can't read it), and 3 more"),
            "{text}"
        );
    }
}
