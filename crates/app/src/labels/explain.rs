pub const EXPLAIN_IT_BACK: &str = "Explain it back";
pub const IN_ONE_SENTENCE: &str = "In one sentence";
pub const CHECK: &str = "Check";
pub const CHECKING: &str = "Checking…";
pub const SKIP: &str = "Skip";
pub const TRY_AGAIN: &str = "Try again";
pub const GO_ON: &str = "Go on";
pub const ONE_GAP: &str = "Almost. One gap:";
pub const IT_WAITS: &str = "It waits in your learning debt.";
pub const SEND_YOUR_SENTENCE: &str = "send your sentence";
pub const SEND_YOUR_ANSWER: &str = "send your answer";

const MINUTE: u32 = 60;

pub fn high_stakes(path: &str) -> String {
    format!("High stakes: {path}")
}

pub fn see(path: &str, line: u32) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    see_all_of(name, line)
}

pub fn see_all_of(path: &str, line: u32) -> String {
    format!("See {path}:{line}")
}

pub fn right(why: &str) -> String {
    format!("Right. {why}")
}

pub fn goes_on(button: &str) -> String {
    format!("{button} goes on.")
}

pub fn learning_took(seconds: u32, of_seconds: u32) -> String {
    let learning = match seconds {
        1 => "1 second".to_string(),
        few if few < 2 * MINUTE => format!("{few} seconds"),
        many => format!("{} minutes", many / MINUTE),
    };
    let task = if of_seconds < MINUTE {
        format!("{of_seconds}-second")
    } else {
        format!("{}-minute", of_seconds / MINUTE)
    };
    format!("Learning took {learning} of this {task} task.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_is_in_words() {
        let line = "Learning took 40 seconds of this 12-minute task.";
        assert_eq!(learning_took(40, 725), line);
        let line = "Learning took 1 second of this 45-second task.";
        assert_eq!(learning_took(1, 45), line);
        let line = "Learning took 3 minutes of this 90-minute task.";
        assert_eq!(learning_took(190, 5_400), line);
    }

    #[test]
    fn a_line_of_code_has_the_files_name() {
        assert_eq!(see("src/auth/login.ts", 58), "See login.ts:58");
    }
}
