use tako_protocol::repo_settings::LearningDial;

pub const TITLE: &str = "Repos";
pub const WHAT_IT_IS: &str = "Settings here follow the repo into every session.";
pub const ANY: &str = "Any";
pub const LEARNING: &str = "Learning";
pub const DEFAULT_LOOP: &str = "Default loop";
pub const FOLDERS: &str = "Folders";
pub const SAME_REMOTE: &str = "same remote, same repo";
pub const BUSINESS_KNOWLEDGE: &str = "Business knowledge";
pub const NEVER_COMMITTED: &str = "never committed";

const HOW_A_REPO_GETS_HERE: &str =
    "A repo shows up here the first time a session opens one of its folders.";

pub fn search(repos: usize) -> String {
    format!("Search {}", counted(repos, "repo"))
}

pub fn sort_by(sort: &str) -> String {
    format!("Sort: {sort}")
}

pub fn only_with_the_dial(dial: Option<LearningDial>) -> String {
    format!("Dial: {}", dial.map_or(ANY, self::dial))
}

pub fn dial(dial: LearningDial) -> &'static str {
    match dial {
        LearningDial::Learn => "Learn",
        LearningDial::Balanced => "Balanced",
        LearningDial::Ship => "Ship",
    }
}

pub fn what_the_dial_does(dial: LearningDial) -> Option<&'static str> {
    match dial {
        LearningDial::Balanced => {
            Some("tako decides per task. Auth and payments always get one question before merge.")
        }
        LearningDial::Learn | LearningDial::Ship => None,
    }
}

pub fn under_a_repo(address: &str, folders: usize) -> String {
    format!("{address} · {}", counted(folders, "folder"))
}

pub fn when_the_loop_runs(yours: &str) -> String {
    format!("Used here unless the task or the session picks another. Yours is {yours}.")
}

pub fn under_the_list(shown: usize, total: usize, newest_first: bool) -> String {
    let order = if newest_first {
        ", most recent first"
    } else {
        ""
    };
    let total = counted(total, "repo");
    format!("{shown} of {total}{order}. {HOW_A_REPO_GETS_HERE}")
}

pub fn no_repo_matches(query: &str) -> String {
    format!("No repo matches \"{query}\".")
}

pub fn cant_list(why: &str) -> String {
    format!("tako can't list your repos: {why}")
}

fn counted(count: usize, name: &str) -> String {
    let ending = if count == 1 { "" } else { "s" };
    format!("{count} {name}{ending}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_repo_and_one_folder_have_no_s() {
        assert_eq!(search(1), "Search 1 repo");
        assert_eq!(search(128), "Search 128 repos");
        let line = under_a_repo("github.com/acme/web", 1);
        assert_eq!(line, "github.com/acme/web · 1 folder");
    }

    #[test]
    fn the_line_under_the_list_says_the_order_only_when_its_by_day() {
        assert!(under_the_list(4, 128, true).starts_with("4 of 128 repos, most recent first. A "));
        assert!(under_the_list(1, 1, false).starts_with("1 of 1 repo. A repo shows up"));
    }
}
