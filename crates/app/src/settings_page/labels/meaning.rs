const MB: u64 = 1_000_000;
const MINUTE: u64 = 60;
const MINUTES_IN_AN_HOUR: u64 = 60;

pub const SEARCH_BY_MEANING: &str = "Search by meaning";
pub const WHAT_IT_DOES: &str = "Other words, same idea.\nIt runs on this Mac.";
pub const BY_WORDS: &str = "By words";
pub const BY_MEANING: &str = "By meaning";
pub const SAMPLE_SEARCH: &str = "slow down when the server is busy";
pub const NOTHING_FOUND: &str = "Nothing found";
pub const SAMPLE_FILE: &str = "sync/retry.md:7";
pub const SAMPLE_LINE: &str = "Wait twice as long after each 429.";
pub const TURN_ON: &str = "Turn on";
pub const TURN_OFF: &str = "Turn off";
pub const STOP: &str = "Stop";
pub const TRY_AGAIN: &str = "Try again";
pub const ON: &str = "✓ On";
pub const STOPPED: &str = "stopped";
pub const WAITS_FOR_THE_MODEL: &str = "waits for the model";
pub const WAITS_ITS_TURN: &str = "waits its turn";
pub const LATER_FOLDERS_SKIP_THIS: &str = "Later folders skip this.";
pub const LOW_POWER_MODE: &str = "tako waits while Low Power Mode is on.";
pub const NO_MODEL: &str = "tako couldn't get the model";
pub const READING_STOPPED: &str = "Search by meaning stopped";

pub fn getting_the_model(done: u64, total: u64) -> String {
    let total = (total + MB / 2) / MB;
    format!("getting the model · {} of {total} MB", done / MB)
}

pub fn reading(done: f32) -> String {
    format!("reading {:.0}%", (done * 100.).floor())
}

pub fn reading_with_time(done: f32, seconds_left: Option<u64>) -> String {
    match seconds_left {
        Some(seconds) => format!("{} · {} left", reading(done), time(seconds)),
        None => reading(done),
    }
}

pub fn about(seconds: u64) -> String {
    format!("about {}", time(seconds))
}

fn time(seconds: u64) -> String {
    let minutes = seconds.div_ceil(MINUTE).max(1);
    if minutes < 2 * MINUTES_IN_AN_HOUR {
        format!("{minutes} min")
    } else {
        format!("{} h", minutes.div_ceil(MINUTES_IN_AN_HOUR))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_is_never_zero_and_long_ones_are_hours() {
        assert_eq!(about(0), "about 1 min");
        assert_eq!(about(61), "about 2 min");
        assert_eq!(about(40 * 60), "about 40 min");
        assert_eq!(about(150 * 60), "about 3 h");
    }

    #[test]
    fn progress_shows_what_is_done() {
        assert_eq!(
            getting_the_model(210_900_000, 624_951_244),
            "getting the model · 210 of 625 MB"
        );
        assert_eq!(
            reading_with_time(0.649, Some(110)),
            "reading 64% · 2 min left"
        );
        assert_eq!(reading_with_time(0.64, None), "reading 64%");
    }
}
