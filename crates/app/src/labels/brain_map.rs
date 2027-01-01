use jiff::Timestamp;
use jiff::tz::TimeZone;
use tako_protocol::learner::{
    Area, GraphShow, LastChange, LearnerGraphResult, LearnerMapResult, LevelChange, MapArea,
    MapSort, Question, ReplayStep, RepoOnTheMap, ShownAreas, WhyItMoved, WorkedOn,
};

use super::{how_long_ago, thousands};

pub const TITLE: &str = "Brain map";
pub const GRAPH: &str = "Graph";
pub const REPO_MAP: &str = "Repo map";
pub const ALL_REPOS: &str = "All repos";
pub const THIS_MONTH: &str = "This month";
pub const NEVER_OPENED: &str = "never opened";
pub const YOU_KNOW_IT: &str = "You know it";
pub const GETTING_THERE: &str = "Getting there";
pub const NEVER_READ: &str = "Never read";
pub const YOU_WROTE_MOST_OF_IT: &str = "You wrote most of it";
pub const SIZE_IS_LINES: &str = "Size = lines of code";
pub const COUNTING: &str = "Counting lines…";
pub const CLICK_IT_AGAIN: &str = "Click it again to open it";
pub const PATH: &str = "Path";
pub const LAST_CHANGE: &str = "Last change";
pub const HIGH_STAKES: &str = "high stakes";
pub const HIGH_STAKES_ASKS: &str =
    "High stakes: tako asks you one question before you merge a change here.";
pub const CANT_SAVE: &str = "tako can't save what you learned";
pub const ANSWERS_MAY_BE_MISSING: &str = "Your last answers may be missing.";
pub const SHOWS_WHAT_WAS_SAVED: &str = "The map still shows what was saved before.";
pub const CANT_COUNT: &str = "tako can't count the lines of this repo";
pub const CANT_DRAW: &str = "tako can't draw your brain map";
pub const TAKE_A_TOUR: &str = "Take a 5-minute tour";
pub const QUIZ_ME: &str = "Quiz me · 3 questions";
pub const I_KNOW_THIS: &str = "I already know this";
pub const YOU_SAID_SO: &str = "You said you know this.";
pub const UNDO: &str = "Undo";
pub const OPEN_IN_THE_EDITOR: &str = "Open in the editor";
pub const ALL_NEW: &str =
    "All of it is new to you. Each box clears as you read it, guess in it, or explain it.";
pub const OR_CLICK_A_BOX: &str = "Or click a box you know, then";
pub const A_CHECK_IS_DUE: &str = "A check is due: your next task here asks you one question.";
pub const YOU_NEVER_OPENED_ONE: &str = "You never opened one.";
pub const YOU_NEVER_OPENED_IT: &str = "You never opened it.";

pub const SEARCH: &str = "Search repos, areas, files";
pub const WORKED_ON: &str = "Worked on";
pub const SHOW: &str = "Show";
pub const CONCEPT: &str = "Concept";
pub const CODE_IN_A_REPO: &str = "Code in a repo";
pub const BRIDGE: &str = "Bridge";
pub const BRIDGE_WITH_ITS_MARK: &str = "✦ Bridge";
pub const NO_CONCEPTS_YET: &str = "No concepts yet";
pub const HOW_CONCEPTS_COME: &str =
    "tako adds them as you finish tasks: a round node for each idea, like OAuth or caching.";
pub const OPEN_THE_REPO_MAP: &str = "Open the repo map";
pub const ESC_SHOWS_ALL: &str = "Esc shows the whole map again.";
pub const ZOOM_OUT: &str = "Zoom out";
pub const ZOOM_IN: &str = "Zoom in";
pub const SHOW_ALL_OF_IT: &str = "Show all of it";
pub const REPLAY_THIS_WEEK: &str = "Replay this week";
pub const IMPORTS_ON: &str = "Imports on";
pub const IMPORTS_OFF: &str = "Imports off";
pub const ESC_STOPS: &str = "Esc  Stop";
pub const ESC_CLOSES: &str = "Esc  Close";
pub const NOTHING_CHANGED: &str = "Nothing changed this week";
pub const WHERE_IT_SHOWS_UP: &str = "Where it shows up";
pub const NEVER_READ_THIS_ONE: &str = "never read";
pub const SHOW_ME: &str = "Show me";
pub const LATER: &str = "Later";
pub const QUIZ_ME_LINK: &str = "Quiz me ›";
pub const QUIZ_ME_SHORT: &str = "Quiz me";

pub const TIMES: [WorkedOn; 3] = [WorkedOn::ThisMonth, WorkedOn::ThisWeek, WorkedOn::AnyTime];

pub const SHOWS: [GraphShow; 4] = [
    GraphShow::Everything,
    GraphShow::ChangedThisWeek,
    GraphShow::AreasYouKnow,
    GraphShow::WithYourNotes,
];

pub fn worked_on(time: WorkedOn) -> &'static str {
    match time {
        WorkedOn::ThisMonth => THIS_MONTH,
        WorkedOn::ThisWeek => "This week",
        WorkedOn::AnyTime => "Any time",
    }
}

pub fn worked_on_when(time: WorkedOn) -> String {
    format!("{WORKED_ON}: {}", worked_on(time).to_lowercase())
}

pub fn show(show: GraphShow) -> &'static str {
    match show {
        GraphShow::Everything => "Everything",
        GraphShow::ChangedThisWeek => "Changed this week",
        GraphShow::AreasYouKnow => "Areas you know",
        GraphShow::WithYourNotes => "Only your own notes",
    }
}

pub fn shows(what: GraphShow) -> String {
    format!("{SHOW}: {}", show(what).to_lowercase())
}

pub fn shown_areas(show: GraphShow, shown: Option<ShownAreas>) -> String {
    let Some(shown) = shown else {
        return String::new();
    };
    match show {
        GraphShow::Everything => String::new(),
        GraphShow::ChangedThisWeek => thousands(shown.changed_this_week),
        GraphShow::AreasYouKnow => thousands(shown.you_know),
        GraphShow::WithYourNotes => thousands(shown.with_your_notes),
    }
}

pub fn repos(count: u32) -> String {
    counted(count, "repo", "repos")
}

pub fn how_much_is_in_it(graph: &LearnerGraphResult, time: WorkedOn) -> String {
    let repos = repos(graph.repos);
    if graph.concepts == 0 {
        return format!("{repos} · 0 concepts yet");
    }
    let worked_on = match time {
        WorkedOn::ThisMonth => Some(format!("{} this month", thousands(graph.worked_on))),
        WorkedOn::ThisWeek => Some(format!("{} this week", thousands(graph.worked_on))),
        WorkedOn::AnyTime => None,
    };
    let known = format!("you know {}%", graph.known_percent);
    let parts = [Some(repos), worked_on, Some(known)];
    let parts: Vec<String> = parts.into_iter().flatten().collect();
    parts.join(" · ")
}

pub fn closed_repo(known_percent: u8, areas: u32) -> String {
    let areas = counted(areas, "area", "areas");
    format!("{known_percent}% known · {areas} · Open ›")
}

pub fn repos_not_drawn(count: u32, time: WorkedOn) -> Option<String> {
    let when = match time {
        WorkedOn::ThisMonth => " you didn't touch this month",
        WorkedOn::ThisWeek => " you didn't touch this week",
        WorkedOn::AnyTime => "",
    };
    (count > 0).then(|| format!("+ {}{when}", repos(count)))
}

const LONGEST_END: usize = 20;

pub fn end_of_a_path(path: &str) -> String {
    let inside = path.trim_end_matches('/');
    let last = inside.rfind('/').map_or(0, |slash| slash + 1);
    let folder = inside[..last].trim_end_matches('/');
    let before = folder.rfind('/').map_or(0, |slash| slash + 1);
    let with_its_folder = &path[before..];
    if with_its_folder.chars().count() <= LONGEST_END {
        with_its_folder.to_string()
    } else {
        path[last..].to_string()
    }
}

pub fn nothing_in_the_graph_has(typed: &str) -> String {
    format!("No repo, area, or file has “{typed}”.")
}

pub fn last_proven(at: &str) -> Option<String> {
    let at = at.parse::<Timestamp>().ok()?;
    let when = when_proven(at, Timestamp::now(), &TimeZone::system());
    Some(format!("Last proven {when}."))
}

pub fn in_a_sentence(concept: &str) -> String {
    let mut letters = concept.chars();
    let Some(first) = letters.next() else {
        return String::new();
    };
    let is_a_name = letters.clone().any(char::is_uppercase);
    if is_a_name {
        concept.to_string()
    } else {
        first.to_lowercase().chain(letters).collect()
    }
}

pub fn why_the_bridge(concept: &str, known_in: &str, repo: &str, path: &str) -> String {
    let concept = in_a_sentence(concept);
    let does = if concept.ends_with('s') {
        "does them too"
    } else {
        "does it too"
    };
    format!("You know {concept} well in {known_in}. {repo}/{path} {does}, and you never read it.")
}

pub fn where_it_is(files: u32, never_read: u32, practice_items: u32) -> String {
    let items = self::practice_items(practice_items);
    let never = match never_read {
        0 => String::new(),
        1 if files == 1 => ", and you never read it".to_string(),
        1 => ", one of them never read".to_string(),
        count => format!(", {count} of them never read"),
    };
    format!("In {}{never}. {items}.", self::files(files))
}

pub fn ask_to_be_shown(concept: &str, known_in: &str, path: &str) -> String {
    let concept = in_a_sentence(concept);
    format!(
        "I know {concept} from {known_in}. Show me how {path} does it: what's the same, \
         what's different, and why. Keep it short, and don't change anything."
    )
}

pub fn nothing_is_lost(day: &str) -> String {
    format!("Your map is as it was on {day}. Nothing is lost.")
}

pub fn what_moved(step: &ReplayStep) -> String {
    let Some(first) = step.moved.first() else {
        return String::new();
    };
    let name = tako_terminal::visible(match &first.area {
        Area::Code { path, .. } => path,
        Area::Concept { name } => name,
    });
    let more = match step.moved.len() - 1 {
        0 => String::new(),
        more => format!(" and {} more", super::with_commas(more)),
    };
    format!("{name}{more} {}, {}.", where_to(first), why(step.why))
}

fn where_to(change: &LevelChange) -> String {
    let way = if change.after >= change.before {
        "went up"
    } else {
        "went down"
    };
    format!("{way} to “{}”", name_of_the_level(change.after))
}

pub fn name_of_the_level(level: u8) -> &'static str {
    match level {
        0 => NEVER_READ,
        1..=3 => GETTING_THERE,
        _ => YOU_KNOW_IT,
    }
}

fn why(why: WhyItMoved) -> String {
    let WhyItMoved::Answered {
        question,
        was_right,
    } = why
    else {
        return match why {
            WhyItMoved::Wrote => "after you wrote in it",
            WhyItMoved::YouKnow => "after you said you know it",
            WhyItMoved::TookItBack => "after you took that back",
            WhyItMoved::Read | WhyItMoved::Answered { .. } => "after you read it",
        }
        .to_string();
    };
    let right = if was_right { "right" } else { "wrong" };
    let what = match question {
        Question::Guess => "guess",
        Question::Hypothesis => "hypothesis",
        Question::Pretest => "pretest answer",
        Question::Trace => "hop",
        Question::ExplainBack => "explain-back",
        Question::Blank => "blank",
        Question::Practice => "practice answer",
        Question::FlashRound => "flash round answer",
        Question::Review => "review answer",
    };
    format!("after a {right} {what}")
}

pub fn path_in_repo(path: &str, repo: &str) -> String {
    format!("{path} in {repo}")
}

fn counted(count: u32, one: &str, many: &str) -> String {
    let noun = if count == 1 { one } else { many };
    format!("{} {noun}", thousands(count))
}

pub fn known(repo: &RepoOnTheMap) -> String {
    match repo.known_percent {
        Some(percent) => format!("{percent}% known"),
        None => NEVER_OPENED.to_string(),
    }
}

pub fn more_repos(count: usize) -> String {
    let count = super::with_commas(count);
    format!("{count} more: type to find one")
}

pub fn no_repo_matches(typed: &str) -> String {
    format!("No repo has “{typed}”.")
}

pub fn how_much_you_know(map: &LearnerMapResult) -> String {
    match map.known_percent {
        0 => "You know 0% of it yet.".to_string(),
        percent => format!("You know {percent}% of it."),
    }
}

pub fn arms_wrote(percent: u8) -> Option<String> {
    (percent > 0).then(|| format!("Arms wrote {percent}% you never read."))
}

pub fn level(area: &MapArea) -> &'static str {
    match area.level {
        0 => NEVER_READ,
        1..=3 => GETTING_THERE,
        _ if area.you_wrote_most => YOU_WROTE_MOST_OF_IT,
        _ => YOU_KNOW_IT,
    }
}

pub fn files(count: u32) -> String {
    counted(count, "file", "files")
}

pub fn never_read_files(count: u32) -> String {
    format!("{NEVER_READ} · {}", files(count))
}

pub fn more_boxes(count: u32) -> String {
    format!("{} more", thousands(count))
}

pub fn filter(files_and_folders: u32, folder: &str) -> String {
    let count = counted(files_and_folders, "file or folder", "files and folders");
    format!("Filter {count} in {folder}")
}

pub fn nothing_has(typed: &str) -> String {
    format!("No file or folder has “{typed}”.")
}

pub const SORTS: [MapSort; 4] = [
    MapSort::KnownLeast,
    MapSort::KnownBest,
    MapSort::NewestChange,
    MapSort::Path,
];

pub const SORT: &str = "Sort";

pub fn sort(by: MapSort) -> &'static str {
    match by {
        MapSort::KnownLeast => "you know it, least first",
        MapSort::KnownBest => "you know it, best first",
        MapSort::NewestChange => "last change, newest first",
        MapSort::Path => "path",
    }
}

pub fn sorted_by(by: MapSort) -> String {
    format!("Sort: {}", sort(by))
}

pub fn with_an_arrow(column: &str, arrow: Option<&str>) -> String {
    match arrow {
        Some(arrow) => format!("{column} {arrow}"),
        None => column.to_string(),
    }
}

pub fn last_change(change: &LastChange) -> String {
    let when = change.at.parse::<Timestamp>().ok();
    let when = when.map(|at| how_long_ago(at, Timestamp::now(), &TimeZone::system()));
    let who = if change.by_you {
        Some("You")
    } else {
        change.by_arm.as_deref()
    };
    let who = who.map(tako_terminal::visible);
    let parts: Vec<String> = who.into_iter().chain(when).collect();
    parts.join(" · ")
}

pub fn how_large(area: &MapArea) -> String {
    let lines = counted(area.lines, "line", "lines");
    format!("{}, {lines}", files(area.files))
}

pub fn what_it_holds(area: &MapArea) -> String {
    let size = how_large(area);
    if area.black_boxes > 0 && area.black_boxes >= area.files {
        return format!("{size}. Arms wrote all of it.");
    }
    format!("{size}.")
}

pub fn how_large_with_practice(area: &MapArea, practice_items: u32) -> String {
    let size = how_large(area);
    match practice_items {
        0 => size,
        items => format!("{size} · {}", self::practice_items(items)),
    }
}

pub fn practice_items(count: u32) -> String {
    counted(count, "practice item", "practice items")
}

pub fn proven(level: &str, last_proven: Option<&str>) -> String {
    let when = last_proven.and_then(|at| at.parse::<Timestamp>().ok());
    match when {
        Some(at) => {
            let when = when_proven(at, Timestamp::now(), &TimeZone::system());
            format!("{level}. Last proven {when}.")
        }
        None => format!("{level}."),
    }
}

pub fn when_proven(at: Timestamp, now: Timestamp, zone: &TimeZone) -> String {
    let day = |time: Timestamp| time.to_zoned_datetime(zone.clone()).date();
    let (then, today) = (day(at), day(now));
    if (today - then).get_days() < 30 {
        return how_long_ago(at, now, zone);
    }
    let month = if then.year() == today.year() {
        then.strftime("%B")
    } else {
        then.strftime("%B %Y")
    };
    format!("in {month}")
}

pub fn marks_its_files(area: &MapArea) -> String {
    let what = match area.files {
        1 => "it".to_string(),
        count => format!("its {}", files(count)),
    };
    format!("Marks {what} as known. Undo stays here.")
}

pub fn why_it_cant_save(why: &str) -> String {
    let why = why.trim().trim_end_matches('.');
    format!("{why}. {ANSWERS_MAY_BE_MISSING}")
}

pub const CODE_AREAS: &str = "Code areas";

pub fn take_a_tour_of(place: &str) -> String {
    format!("{TAKE_A_TOUR} of {place}")
}

pub fn ask_for_a_tour(place: &str) -> String {
    format!(
        "Give me a 5-minute tour of {place}. Start with what it does and why it's there. \
         Then take me through the files I should read first. Don't change anything."
    )
}

pub fn ask_for_a_quiz(place: &str) -> String {
    format!(
        "Quiz me on {place} with 3 questions, one at a time. \
         Wait for my answer, then tell me what I missed. Don't change anything."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_proof_says_the_day_then_the_month() {
        let zone = TimeZone::fixed(jiff::tz::offset(1));
        let now = "2026-12-31T10:00:00Z".parse().unwrap();
        let shown = |at: &str| when_proven(at.parse().unwrap(), now, &zone);
        assert_eq!(shown("2026-12-31T08:00:00Z"), "today");
        assert_eq!(shown("2026-12-22T08:00:00Z"), "last week");
        assert_eq!(shown("2026-09-12T08:00:00Z"), "in September");
        assert_eq!(shown("2025-09-12T08:00:00Z"), "in September 2025");
    }

    #[test]
    fn a_node_shows_the_end_of_its_path() {
        assert_eq!(end_of_a_path("src/sync/client.ts"), "sync/client.ts");
        assert_eq!(end_of_a_path("src/pages/"), "src/pages/");
        assert_eq!(end_of_a_path("README.md"), "README.md");
        let long = "src/components/SyncBanner.tsx";
        assert_eq!(end_of_a_path(long), "SyncBanner.tsx");
    }

    #[test]
    fn a_concept_starts_small_in_a_sentence_unless_it_is_a_name() {
        assert_eq!(in_a_sentence("Retries"), "retries");
        assert_eq!(in_a_sentence("OAuth"), "OAuth");
        assert_eq!(in_a_sentence("SQL migrations"), "SQL migrations");
    }

    #[test]
    fn a_step_says_what_moved_and_why() {
        let change = |name: &str| LevelChange {
            area: Area::Concept {
                name: name.to_string(),
            },
            before: 3,
            after: 4,
        };
        let mut step = ReplayStep {
            at: String::new(),
            why: WhyItMoved::Answered {
                question: Question::Guess,
                was_right: true,
            },
            moved: vec![change("Retries")],
        };
        let says = "Retries went up to “You know it”, after a right guess.";
        assert_eq!(what_moved(&step), says);
        step.moved.push(change("Caching"));
        step.why = WhyItMoved::Read;
        let says = "Retries and 1 more went up to “You know it”, after you read it.";
        assert_eq!(what_moved(&step), says);
    }

    #[test]
    fn a_card_counts_the_files_you_never_read() {
        let says = "In 3 files, one of them never read. 2 practice items.";
        assert_eq!(where_it_is(3, 1, 2), says);
        assert_eq!(where_it_is(2, 0, 1), "In 2 files. 1 practice item.");
    }
}
