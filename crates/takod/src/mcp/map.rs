use std::path::{Component, Path};

use rmcp::model::Tool;
use serde::Deserialize;
use serde_json::{Value, json};
use tako_protocol::arm::ArmId;
use tako_protocol::learning_session::Topic;
use tako_protocol::storage::RepoId;
use tako_protocol::trace::MapFile;

use super::loop_tools::{MAP_SET, NOT_YOURS, part_of, read, repo_named, tool as tako_tool};
use super::words::Words;
use crate::daemon::Daemon;
use crate::learner::imports::{self, CodeFile};
use crate::learning_session::{self, HopToFind, Map};
use crate::loops::changes;
use crate::loops::record::{RunArm, TaskRun};

const FEWEST_FILES: usize = 4;
const MOST_FILES: usize = 10;
const FEWEST_HOPS: usize = 3;
const MOST_HOPS: usize = 6;
const LONGEST_TEXT: usize = 160;
const LONGEST_NAME: usize = 60;
const YOU_KNOW_IT_FROM: u8 = 4;
const ABOUT: &str = "Give the user the map, and one path through it. They see the files. They find each hop themselves, so they never see a hop, its line, or its hint before that.";
const SAVED: &str = "Saved. Never name a hop of the path to the user, now or later. End your turn with your handoff.";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    files: Vec<FileArgs>,
    follow: String,
    hops: Vec<HopArgs>,
    first_change: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileArgs {
    repo: String,
    path: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct HopArgs {
    repo: String,
    path: String,
    line: u32,
    name: String,
    question: String,
    hint: String,
}

pub fn is_open_to(run: &TaskRun, arm: &RunArm) -> bool {
    learning_session::makes_the_map(run, &arm.stage) && learning_session::map_can_still_change(run)
}

pub fn set(daemon: &Daemon, arm: &ArmId, arguments: Value) -> Result<String, String> {
    let args: Args = read(arguments, MAP_SET)?;
    let (run, _) = part_of(daemon, arm)
        .filter(|(run, own)| is_open_to(run, own))
        .ok_or(NOT_YOURS)?;
    if !(FEWEST_FILES..=MOST_FILES).contains(&args.files.len()) {
        return Err(format!("Give {FEWEST_FILES} to {MOST_FILES} files."));
    }
    if !(FEWEST_HOPS..=MOST_HOPS).contains(&args.hops.len()) {
        return Err(format!("Give {FEWEST_HOPS} to {MOST_HOPS} hops."));
    }
    let words = Words::of(daemon);
    let mut files: Vec<MapFile> = Vec::new();
    for own in &args.files {
        let file = file_of(daemon, &run, own)?;
        if files
            .iter()
            .any(|other| other.repo == file.repo && other.path == file.path)
        {
            return Err(format!("{} is in files twice.", file.path));
        }
        files.push(file);
    }
    let follow = words.one_line("follow", &args.follow, LONGEST_TEXT)?;
    let hops = args.hops.iter().map(|own| {
        let file = place_of(&run, &files, own)?;
        Ok(HopToFind {
            file,
            line: own.line,
            name: words.one_line("each name", &own.name, LONGEST_NAME)?,
            question: words.one_line("each question", &own.question, LONGEST_TEXT)?,
            hint: words.one_line("each hint", &own.hint, LONGEST_TEXT)?,
        })
    });
    let hops = hops.collect::<Result<Vec<HopToFind>, String>>()?;
    for hop in &hops {
        is_on_its_line(daemon, &run, &files[hop.file], hop)?;
    }
    gives_nothing_away(&files, &follow, &hops)?;
    let map = Map {
        imports: imports_between(&run, &files),
        follow,
        files,
        hops,
        first_change: words.one_line("first_change", &args.first_change, LONGEST_TEXT)?,
    };
    if !learning_session::map_is_set(daemon, &run, map) {
        return Err(NOT_YOURS.to_string());
    }
    Ok(SAVED.to_string())
}

fn file_of(daemon: &Daemon, run: &TaskRun, own: &FileArgs) -> Result<MapFile, String> {
    let repo = repo_named(run, &own.repo)?;
    let path = own.path.trim_start_matches("./").to_string();
    let text = is_inside(&path)
        .then(|| changes::text_of(daemon, run, &repo, &path))
        .flatten();
    let text = text.ok_or_else(|| format!("{path} isn't a file that the user may see."))?;
    let topic = Topic {
        name: String::new(),
        repo: Some(repo.clone()),
        files: vec![path.clone()],
        concepts: Vec::new(),
    };
    Ok(MapFile {
        repo,
        path,
        lines: text.lines().count(),
        you_knew_it: daemon.learner().level_of(&topic) >= YOU_KNOW_IT_FROM,
    })
}

fn is_inside(path: &str) -> bool {
    let mut parts = Path::new(path).components();
    parts.all(|part| matches!(part, Component::Normal(_)))
}

fn place_of(run: &TaskRun, files: &[MapFile], hop: &HopArgs) -> Result<usize, String> {
    let repo = repo_named(run, &hop.repo)?;
    let path = hop.path.trim_start_matches("./");
    let place = files
        .iter()
        .position(|file| file.repo == repo && file.path == path);
    place.ok_or_else(|| format!("{path} is in a hop, so put it in files too."))
}

fn is_on_its_line(
    daemon: &Daemon,
    run: &TaskRun,
    file: &MapFile,
    hop: &HopToFind,
) -> Result<(), String> {
    let HopToFind { line, name, .. } = hop;
    let text = changes::line_of(daemon, run, &file.repo, &file.path, *line);
    let text = text.unwrap_or_default().to_lowercase();
    let holds_it = |name: &str| words_in(name).all(|word| has_word(&text, word));
    if words_in(&name.to_lowercase()).next().is_some() && holds_it(&name.to_lowercase()) {
        return Ok(());
    }
    Err(format!(
        "Line {line} of {} doesn't hold {name}. Give the line that does.",
        file.path
    ))
}

fn gives_nothing_away(files: &[MapFile], follow: &str, hops: &[HopToFind]) -> Result<(), String> {
    for hop in hops {
        if let Some(word) = named_file(&files[hop.file], follow) {
            return Err(format!("follow gives {word} away. Leave it out."));
        }
    }
    for pair in hops.windows(2) {
        if pair[0].file == pair[1].file {
            let HopToFind { name, .. } = &pair[1];
            return Err(format!(
                "{name} is in the same file as the hop before it. Each hop goes to another file."
            ));
        }
    }
    for (at, own) in hops.iter().enumerate() {
        for hidden in &hops[at..] {
            for (field, text) in [("question", &own.question), ("hint", &own.hint)] {
                if let Some(word) = names(hidden, &files[hidden.file], text) {
                    return Err(format!(
                        "The {field} of hop {} gives {word} away. Say it without that name.",
                        at + 1
                    ));
                }
            }
        }
    }
    Ok(())
}

pub(super) fn given_away<'a>(map: &'a Map, from: usize, text: &str) -> Option<&'a str> {
    let hidden = map.hops.iter().skip(from);
    hidden
        .filter_map(|hop| names(hop, map.files.get(hop.file)?, text))
        .next()
}

fn names<'a>(hop: &'a HopToFind, file: &'a MapFile, text: &str) -> Option<&'a str> {
    let name = hop.name.trim_end_matches("()");
    let is_named = has_word(&text.to_lowercase(), &name.to_lowercase());
    is_named.then_some(name).or_else(|| named_file(file, text))
}

fn named_file<'a>(file: &'a MapFile, text: &str) -> Option<&'a str> {
    let name = file.path.rsplit('/').next().unwrap_or(&file.path);
    has_word(&text.to_lowercase(), &name.to_lowercase()).then_some(name)
}

fn words_in(text: &str) -> impl Iterator<Item = &str> {
    text.split(|own| !is_in_a_word(own))
        .filter(|word| !word.is_empty())
}

fn has_word(text: &str, word: &str) -> bool {
    !word.is_empty()
        && text.match_indices(word).any(|(at, _)| {
            let before = text[..at].chars().next_back();
            let after = text[at + word.len()..].chars().next();
            !before.is_some_and(is_in_a_word) && !after.is_some_and(is_in_a_word)
        })
}

fn is_in_a_word(own: char) -> bool {
    own.is_alphanumeric() || own == '_'
}

fn imports_between(run: &TaskRun, files: &[MapFile]) -> Vec<(usize, usize)> {
    let of_a_repo = |repo: &RepoId| {
        let own = files.iter().enumerate();
        let own = own.filter(|(_, file)| file.repo == *repo);
        let own: Vec<CodeFile> = own
            .map(|(node, file)| CodeFile {
                node,
                path: &file.path,
            })
            .collect();
        let folder = run.place_in(repo).map(|place| place.folder());
        folder.map_or_else(Default::default, |folder| imports::between(folder, &own))
    };
    run.places
        .iter()
        .flat_map(|(repo, _)| of_a_repo(repo))
        .collect()
}

pub fn tool(run: &TaskRun) -> Tool {
    let repos: Vec<&str> = run.places.iter().map(|(repo, _)| repo.0.as_str()).collect();
    let text = |longest: usize, about: &str| json!({ "type": "string", "maxLength": longest, "description": about });
    let repo = json!({ "type": "string", "enum": repos });
    let path = json!({ "type": "string", "description": "The path from the root of the repo" });
    let file = json!({
        "type": "object",
        "properties": { "repo": repo, "path": path },
        "required": ["repo", "path"]
    });
    let hop = json!({
        "type": "object",
        "properties": {
            "repo": repo,
            "path": path,
            "line": { "type": "integer", "minimum": 1, "description": "The line that holds the name, in the file as it is now" },
            "name": text(LONGEST_NAME, "What is on that line, like: push() or POST /sync"),
            "question": text(LONGEST_TEXT, "What the user looks for, like: Where does it compare versions? Without the name or the file of this hop or a later one"),
            "hint": text(LONGEST_TEXT, "How to look for it, not where, like: Look at what the route calls after it reads the body")
        },
        "required": ["repo", "path", "line", "name", "question", "hint"]
    });
    let schema = json!({
        "type": "object",
        "properties": {
            "files": { "type": "array", "items": file, "minItems": FEWEST_FILES, "maxItems": MOST_FILES, "description": "The files that matter for the user's goal, in the order to read them. Put files in it that aren't on the path too" },
            "follow": text(LONGEST_TEXT, "The path in one sentence, like: Follow a write from the client to the row in the database"),
            "hops": { "type": "array", "items": hop, "minItems": FEWEST_HOPS, "maxItems": MOST_HOPS, "description": "The path, from its start to its end. Each hop is in another file than the one before it" },
            "first_change": text(LONGEST_TEXT, "A small change near the user's goal, with a low risk, that they can do after, like: Test two edits with the same version")
        },
        "required": ["files", "follow", "hops", "first_change"]
    });
    tako_tool(MAP_SET, ABOUT, schema)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files() -> Vec<MapFile> {
        let file = |path: &str| MapFile {
            repo: RepoId("github.com/example/api".to_string()),
            path: path.to_string(),
            lines: 20,
            you_knew_it: false,
        };
        ["sync/client.ts", "routes/sync.ts", "services/merge.ts"]
            .map(file)
            .to_vec()
    }

    fn hop(file: usize, name: &str, question: &str, hint: &str) -> HopToFind {
        HopToFind {
            file,
            line: 1,
            name: name.to_string(),
            question: question.to_string(),
            hint: hint.to_string(),
        }
    }

    fn path() -> Vec<HopToFind> {
        vec![
            hop(
                0,
                "push()",
                "Where does a write start?",
                "Look for a button.",
            ),
            hop(1, "POST /sync", "Who gets it?", "Look for a route."),
            hop(2, "merge()", "Where are versions compared?", "Read on."),
        ]
    }

    fn refused(change: impl FnOnce(&mut Vec<HopToFind>)) -> String {
        let mut hops = path();
        change(&mut hops);
        gives_nothing_away(&files(), "Follow a write.", &hops).unwrap_err()
    }

    #[test]
    fn a_path_that_hides_its_hops_is_fine() {
        assert_eq!(
            gives_nothing_away(&files(), "Follow a write.", &path()),
            Ok(())
        );
        let mut names_an_earlier_one = path();
        names_an_earlier_one[2].hint = "Follow push() in client.ts.".to_string();
        let checked = gives_nothing_away(&files(), "Follow a write.", &names_an_earlier_one);
        assert_eq!(checked, Ok(()));
    }

    #[test]
    fn a_question_or_a_hint_never_names_its_hop_or_a_later_one() {
        let own_name = refused(|hops| hops[0].question = "Where is Push?".to_string());
        assert!(
            own_name.contains("The question of hop 1 gives push away"),
            "{own_name}"
        );
        let own_file = refused(|hops| hops[1].hint = "Open sync.ts.".to_string());
        assert!(
            own_file.contains("The hint of hop 2 gives sync.ts away"),
            "{own_file}"
        );
        let later = refused(|hops| hops[0].hint = "It ends in merge().".to_string());
        assert!(later.contains("gives merge away"), "{later}");
        let follow = gives_nothing_away(&files(), "Follow it to merge.ts.", &path());
        assert!(follow.unwrap_err().contains("follow gives merge.ts away"));
    }

    #[test]
    fn two_hops_in_a_row_are_in_two_files() {
        let same = refused(|hops| hops[1].file = 0);
        assert!(same.contains("another file"), "{same}");
    }

    #[test]
    fn a_word_is_a_whole_word() {
        assert!(has_word("router.post('/sync')", "post"));
        assert!(!has_word("repost(x)", "post"));
        assert!(!has_word("push_all()", "push"));
        assert!(!has_word("anything", ""));
    }

    #[test]
    fn a_path_stays_in_its_repo() {
        assert!(is_inside("src/a.ts"));
        for outside in ["../a.ts", "/etc/hosts", "src/../../a.ts"] {
            assert!(!is_inside(outside), "{outside}");
        }
    }
}
