use std::path::Path;
use std::sync::Arc;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use rmcp::model::Tool;
use serde::Deserialize;
use serde_json::{Value, json};
use tako_protocol::arm::ArmId;
use tako_protocol::learner::Ability;
use tako_protocol::storage::RepoId;
use url::Url;

use super::loop_tools::{ITEM_ADD, NOT_YOURS, read, tool as tako_tool};
use super::passed_tests::passed_in;
use super::proof::Proof;
use super::task_files::TaskFiles;
use super::words::Words;
use crate::daemon::Daemon;
use crate::learning::{self, SCRIBE};
use crate::learning_session;
use crate::loops::changes;
use crate::loops::record::TaskRun;
use crate::practice::{
    FixedError, Format, GAP, Head, Item, Lines, Made, MadeFrom, Passed, ProvenTest, ReadThis,
    Shelf, Source, SourceLines, first_day, fits_its_format, name_of, runs_a_test,
};
use crate::{tasks, timestamp};

const LONGEST_QUESTION: usize = 240;
const LONGEST_ANSWER: usize = 400;
const LONGEST_CHOICE: usize = 100;
const LONGEST_NAME: usize = 60;
const LONGEST_COMMAND: usize = 300;
const LONGEST_VERSION: usize = 40;
const MOST_LINES_OF_CODE: usize = 14;
const MOST_LINES_OF_A_SOURCE: usize = 60;
const MOST_CONCEPTS: usize = 3;
const MOST_LINKS: usize = 3;
const MOST_MINUTES: u8 = 60;
const LOWEST_TIER: u8 = 3;
const ABOUT: &str = "Make one practice item from something that happened in this task. tako checks its source before it saves it.";
const ONLY_REASONED: &str = "No item: the source doesn't show the answer. Go on without it.";
const HAS_A_SECRET: &str = "No item: its answer has a secret in it. Go on without it.";
const ASKED_ALREADY: &str = "No item: another one already asks about this. Go on without it.";
const ONLY_FOR_AN_ERROR: &str =
    "Use the source error for a line about an error that an arm fixed, and only for that one.";
const GOES_AWAY: &str = "No item: this code goes away with the session. Use a page that an arm read, or go on without it.";
const NEEDS_THE_CODE_NOW: &str = "This format runs a command on the code as it is now. Leave out before_the_fix, or pick flashcard, explain, multiple_choice, or order_lines.";
const AN_EXERCISE: &str = "No item: this code is the exercise, and it goes away. Use code that was there before, or a page that an arm read.";
const SAVED: &str = "Saved.";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    about: usize,
    question: String,
    answer: String,
    is_shown_in_the_source: bool,
    format: Format,
    ability: Ability,
    source: SourceArgs,
    #[serde(default)]
    choices: Vec<String>,
    right: Option<usize>,
    #[serde(default)]
    in_order: Vec<String>,
    code: Option<String>,
    command: Option<String>,
    #[serde(default)]
    concepts: Vec<String>,
    #[serde(default)]
    read_this: Vec<ReadThis>,
}

#[derive(Debug, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "snake_case",
    deny_unknown_fields
)]
enum SourceArgs {
    Code {
        file: String,
        lines: Lines,
        #[serde(default)]
        before_the_fix: bool,
    },
    Test {
        file: String,
        lines: Lines,
        command: String,
    },
    Doc {
        url: String,
        tier: u8,
        version: Option<String>,
    },
    Error {},
}

impl SourceArgs {
    fn is_before_the_fix(&self) -> bool {
        matches!(
            self,
            SourceArgs::Code {
                before_the_fix: true,
                ..
            }
        )
    }
}

struct Checked {
    source: Source,
    text: Option<String>,
    repo: Option<RepoId>,
}

pub async fn add(daemon: &Arc<Daemon>, arm: &ArmId, arguments: Value) -> Result<String, String> {
    let args: Args = read(arguments, ITEM_ADD)?;
    let run = learning::scribe_of(daemon, arm).ok_or(NOT_YOURS)?;
    if !args.is_shown_in_the_source {
        return Ok(ONLY_REASONED.to_string());
    }
    let needs_the_code_now = args.format.needs_a_command() || runs_a_test(args.format);
    if args.source.is_before_the_fix() && needs_the_code_now {
        return Err(NEEDS_THE_CODE_NOW.to_string());
    }
    let words = Words::of(daemon);
    let answer = one_line(&args.answer);
    if words.one_line("answer", &answer, LONGEST_ANSWER)? != answer {
        return Ok(HAS_A_SECRET.to_string());
    }
    let proof = Proof::of(daemon, &run);
    let about = args.about;
    let fixed = learning::fixed_error(&run, about);
    let checked = match fixed {
        Some(fixed) => error_source(&args.source, fixed)?,
        None => check_source(daemon, &run, &proof, &words, &args.source).await?,
    };
    let stays = |repo: &RepoId| daemon.repo_that_stays(&run.session, repo);
    if checked
        .repo
        .as_ref()
        .is_some_and(|repo| stays(repo).is_none())
    {
        return Ok(GOES_AWAY.to_string());
    }
    if is_an_exercise(daemon, &run, &checked).await {
        return Ok(AN_EXERCISE.to_string());
    }
    let typed_command = args.command.clone();
    let item = item(
        args,
        answer,
        checked.source,
        &words,
        &proof,
        made(&run, arm),
    )?;
    fits_its_format(&item, checked.text.as_deref())?;
    let checked_repo = checked.repo;
    let repo = checked_repo.clone().or_else(|| stays(first_repo(&run)?));
    let shelf = Shelf::of(&daemon.config().home, repo.as_ref());
    let like_it = shelf.active_like(&item);
    if like_it.map_err(|error| not_saved(&error))?.is_some() {
        return Ok(ASKED_ALREADY.to_string());
    }
    let from = learning::takes_a_place(daemon, &run.session, about)?;
    let item = made_from(item, from);
    let passed = test_that_passed(daemon, &run, checked_repo.as_ref(), &item, typed_command);
    match shelf.put(&item) {
        Ok(path) => {
            if let Some(passed) = passed {
                keep_the_test(&shelf, &path, &item, passed);
            }
            say_when_it_comes_back(daemon, &run, from);
            Ok(SAVED.to_string())
        }
        Err(error) => {
            learning::gives_the_place_back(daemon, &run.session, about);
            Err(not_saved(&error))
        }
    }
}

async fn is_an_exercise(daemon: &Arc<Daemon>, run: &TaskRun, checked: &Checked) -> bool {
    let (Some(repo), Some(lines)) = (&checked.repo, checked.source.lines()) else {
        return false;
    };
    if run.learns.is_none() || lines.before_the_fix {
        return false;
    }
    let changed = changes::changed_files(daemon, run).await;
    changed
        .get(repo)
        .is_some_and(|files| files.contains(&lines.path))
}

fn test_that_passed(
    daemon: &Daemon,
    run: &TaskRun,
    repo: Option<&RepoId>,
    item: &Item,
    typed_command: Option<String>,
) -> Option<Passed> {
    let command = typed_command.filter(|_| runs_a_test(item.head.format))?;
    let is_shown_as_it_ran = item.head.command.as_ref() == Some(&command);
    if !is_shown_as_it_ran {
        return None;
    }
    passed_in(daemon, run, repo?, &command)
}

fn keep_the_test(shelf: &Shelf, path: &Path, item: &Item, passed: Passed) {
    let Some(test) = ProvenTest::new(&name_of(path), item, passed) else {
        return;
    };
    if let Err(error) = shelf.proven_tests().keep(&test) {
        tracing::warn!(%error, "can't keep the test of a practice item");
    }
}

fn say_when_it_comes_back(daemon: &Daemon, run: &TaskRun, from: MadeFrom) {
    let due = first_day(from, Timestamp::now(), &TimeZone::system());
    let saved = tasks::saved_for_practice(daemon, &run.session, &run.task, due);
    if let Err(error) = saved {
        tracing::warn!(?error, "can't say when a practice item comes back");
    }
    learning_session::an_item_comes_back(daemon, &run.session, due);
}

fn not_saved(error: &std::io::Error) -> String {
    format!("tako can't save the item: {error}.")
}

fn first_repo(run: &TaskRun) -> Option<&RepoId> {
    run.places.first().map(|(repo, _)| repo)
}

fn made(run: &TaskRun, arm: &ArmId) -> Made {
    Made {
        at: timestamp::now_in_seconds(),
        by: SCRIBE.to_string(),
        from: MadeFrom::New,
        session: run.session.clone(),
        task: run.task.clone(),
        arm: arm.clone(),
    }
}

fn made_from(mut item: Item, from: MadeFrom) -> Item {
    item.head.made.from = from;
    item
}

fn error_source(source: &SourceArgs, fixed: FixedError) -> Result<Checked, String> {
    match source {
        SourceArgs::Error {} => Ok(Checked {
            source: Source::Error(fixed),
            text: None,
            repo: None,
        }),
        _ => Err(ONLY_FOR_AN_ERROR.to_string()),
    }
}

async fn check_source(
    daemon: &Daemon,
    run: &TaskRun,
    proof: &Proof,
    words: &Words,
    source: &SourceArgs,
) -> Result<Checked, String> {
    match source {
        SourceArgs::Code {
            file,
            lines,
            before_the_fix,
        } => {
            let (repo, found, text) = if *before_the_fix {
                lines_before_the_fix(daemon, run, file, *lines).await?
            } else {
                lines_of(daemon, run, file, *lines).await?
            };
            Ok(Checked {
                source: Source::Code(found),
                text: Some(text),
                repo: Some(repo),
            })
        }
        SourceArgs::Test {
            file,
            lines,
            command,
        } => {
            let passed_with = words.one_line("command", command, LONGEST_COMMAND)?;
            proof.output_of(command)?;
            let (repo, test, text) = lines_of(daemon, run, file, *lines).await?;
            Ok(Checked {
                source: Source::Test { test, passed_with },
                text: Some(text),
                repo: Some(repo),
            })
        }
        SourceArgs::Error {} => Err(ONLY_FOR_AN_ERROR.to_string()),
        SourceArgs::Doc { url, tier, version } => {
            if !(1..=LOWEST_TIER).contains(tier) {
                return Err("tier is 1, 2, or 3.".to_string());
            }
            let version = version.as_deref();
            let version = version.map(|own| words.one_line("version", own, LONGEST_VERSION));
            Ok(Checked {
                source: Source::Doc {
                    doc: opened_page(proof, words, url)?,
                    tier: *tier,
                    version: version.transpose()?,
                },
                text: None,
                repo: None,
            })
        }
    }
}

fn are_few(lines: Lines) -> Result<(), String> {
    if lines.to - lines.from >= MOST_LINES_OF_A_SOURCE {
        return Err(format!(
            "Name at most {MOST_LINES_OF_A_SOURCE} lines of the source."
        ));
    }
    Ok(())
}

async fn lines_before_the_fix(
    daemon: &Daemon,
    run: &TaskRun,
    file: &str,
    lines: Lines,
) -> Result<(RepoId, SourceLines, String), String> {
    let path = file.trim_start_matches("./");
    are_few(lines)?;
    let changed = changes::changed_files(daemon, run).await;
    let mut changed = changed.into_iter();
    let repo = changed.find(|(_, files)| files.iter().any(|own| own == path));
    let (repo, _) =
        repo.ok_or_else(|| format!("This task didn't change {path}. Leave out before_the_fix."))?;
    let before = changes::text_before(daemon, run, &repo, path).await;
    let before = before.ok_or_else(|| format!("{path} has no old lines to show."))?;
    let text = lines
        .in_text(&before.text)
        .ok_or_else(|| format!("{path} had no lines {lines} before this task."))?;
    let found = SourceLines::new(path, lines, &text);
    let now = changes::text_of(daemon, run, &repo, path);
    if now.is_some_and(|now| found.find_in(&now).is_some()) {
        return Err(format!(
            "These lines are still in {path}. Name them as they are now, and leave out before_the_fix."
        ));
    }
    Ok((repo, found.before_the_fix(&before.commit), text))
}

async fn lines_of(
    daemon: &Daemon,
    run: &TaskRun,
    file: &str,
    lines: Lines,
) -> Result<(RepoId, SourceLines, String), String> {
    let path = file.trim_start_matches("./");
    are_few(lines)?;
    let files = TaskFiles::of(daemon, run, None).await;
    let repo = files.repo_with(path);
    let repo = repo.ok_or_else(|| format!("Not in the repo: {path}."))?;
    let text = changes::text_of(daemon, run, repo, path)
        .ok_or_else(|| format!("The user may not see {path}."))?;
    let text = lines
        .in_text(&text)
        .ok_or_else(|| format!("{path} has no lines {lines}."))?;
    Ok((repo.clone(), SourceLines::new(path, lines, &text), text))
}

pub(super) fn opened_page(proof: &Proof, words: &Words, url: &str) -> Result<String, String> {
    let page = Url::parse(url).ok().filter(|page| page.scheme() == "https");
    let page = page.ok_or_else(|| format!("{url} isn't an https link."))?;
    if page.has_authority() && (!page.username().is_empty() || page.password().is_some()) {
        return Err("Leave the sign-in out of the link.".to_string());
    }
    if !proof.opened(url) {
        return Err(format!(
            "No arm opened {url} in this task. Name only a page that an arm read."
        ));
    }
    words.one_line("url", url, LONGEST_COMMAND)
}

fn item(
    args: Args,
    answer: String,
    source: Source,
    words: &Words,
    proof: &Proof,
    made: Made,
) -> Result<Item, String> {
    let choice = |text: &String| words.one_line("each choice", text, LONGEST_CHOICE);
    let choices: Vec<String> = args.choices.iter().map(choice).collect::<Result<_, _>>()?;
    let line = |text: &String| words.code("each line", text, 1);
    let in_order: Vec<String> = args.in_order.iter().map(line).collect::<Result<_, _>>()?;
    let code = args.code.as_deref();
    let code = code.map(|code| words.code("code", code, MOST_LINES_OF_CODE));
    if let Some(command) = &args.command {
        let output = proof.output_of(command)?;
        let right = args
            .right
            .and_then(|right| choices.get(right.checked_sub(1)?));
        let is_shown = right.is_some_and(|right| output.contains(right.as_str()));
        if args.format.answer_is_in_the_output() && !is_shown {
            return Err(
                "The output of the command doesn't have the right choice in it.".to_string(),
            );
        }
    }
    let command = args.command.as_deref();
    let command = command.map(|command| words.one_line("command", command, LONGEST_COMMAND));
    if args.concepts.len() > MOST_CONCEPTS {
        return Err(format!("Name at most {MOST_CONCEPTS} concepts."));
    }
    let concept = |name: &String| words.one_line("each concept", name, LONGEST_NAME);
    if args.read_this.len() > MOST_LINKS {
        return Err(format!("Give at most {MOST_LINKS} links to read."));
    }
    let link = |link: &ReadThis| {
        Ok(ReadThis {
            url: opened_page(proof, words, &link.url)?,
            look_for: words.one_line("look_for", &link.look_for, LONGEST_CHOICE)?,
            minutes: link.minutes.clamp(1, MOST_MINUTES),
        })
    };
    let read_this: Result<Vec<ReadThis>, String> = args.read_this.iter().map(link).collect();
    Ok(Item {
        head: Head {
            format: args.format,
            ability: args.ability,
            state: None,
            concepts: args
                .concepts
                .iter()
                .map(concept)
                .collect::<Result<_, _>>()?,
            choices,
            right: args.right,
            in_order,
            code: code.transpose()?,
            command: command.transpose()?,
            source,
            read_this: read_this?,
            made,
        },
        question: words.one_line("question", &args.question, LONGEST_QUESTION)?,
        answer,
    })
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn tool() -> Tool {
    let text = |longest: usize, about: &str| json!({ "type": "string", "maxLength": longest, "description": about });
    let source = json!({
        "type": "object",
        "properties": {
            "kind": { "type": "string", "enum": ["code", "test", "doc", "error"], "description": "code: lines that show the answer. test: a test that proves it, and the command it passed with. doc: a page that an arm opened in this task. error: the error on the line you name in about, with nothing else to fill in" },
            "file": { "type": "string", "description": "For code and test: a path from the root of the repo" },
            "lines": { "type": "string", "description": "For code and test: the lines in the file as it is now, like 41-45. With before_the_fix: the lines in the old file, which the diff shows with a minus" },
            "before_the_fix": { "type": "boolean", "description": "For code: true when the item is about a bug that this task fixed. tako then shows the old lines, the ones that had the bug" },
            "command": { "type": "string", "description": "For test: the command that an arm ran, word for word" },
            "url": { "type": "string", "description": "For doc: the https link" },
            "tier": { "type": "integer", "minimum": 1, "maximum": LOWEST_TIER, "description": "For doc. 1: official docs, a spec, or the code. 2: a trusted engineering source. 3: anything else" },
            "version": { "type": "string", "description": "For doc: the version or the date it describes" }
        },
        "required": ["kind"]
    });
    let link = json!({
        "type": "object",
        "properties": {
            "url": { "type": "string", "description": "A page that an arm opened in this task" },
            "look_for": text(LONGEST_CHOICE, "What to look for on the page"),
            "minutes": { "type": "integer", "minimum": 1, "maximum": MOST_MINUTES }
        },
        "required": ["url", "look_for", "minutes"]
    });
    let choice = json!({ "type": "string", "maxLength": LONGEST_CHOICE });
    let schema = json!({
        "type": "object",
        "properties": {
            "about": { "type": "integer", "minimum": 1, "description": "The number of the line under What may become an item" },
            "question": text(LONGEST_QUESTION, "One question, like: Why does the retry send a key with each batch? For drill, name the function first, and then what it does: Rebuild backoff(). It doubles the wait on each try."),
            "answer": text(LONGEST_ANSWER, "The answer, in one or two short sentences"),
            "is_shown_in_the_source": { "type": "boolean", "description": "true when the source itself shows the answer. false when you only reasoned it" },
            "format": { "type": "string", "enum": ["flashcard", "explain", "trace", "order_lines", "multiple_choice", "coding", "break_it", "drill"] },
            "ability": { "type": "string", "enum": ["understanding", "reading", "debugging"], "description": "What the item trains" },
            "source": source,
            "choices": { "type": "array", "items": choice, "minItems": 2, "maxItems": 4, "description": "For multiple_choice, trace, and break_it" },
            "right": { "type": "integer", "minimum": 1, "description": "The number of the right choice. The first one is 1" },
            "in_order": { "type": "array", "items": { "type": "string" }, "minItems": 3, "maxItems": 8, "description": "For order_lines: lines of the source, in their right order" },
            "code": { "type": "string", "description": format!("For trace: the code, as it is in the source. For coding: the code with {GAP} once, where the user writes. For drill: the whole function as it is in the source, with {GAP} on a line of its own in place of its body. For break_it: the change") },
            "command": { "type": "string", "description": "For trace, coding, and break_it: a command that an arm ran in this task, word for word. For trace and break_it, its output has the right choice in it. For drill: the test of the function, when one passed" },
            "concepts": { "type": "array", "items": { "type": "string", "maxLength": LONGEST_NAME }, "maxItems": MOST_CONCEPTS, "description": "The concepts it's about, with the names you tagged" },
            "read_this": { "type": "array", "items": link, "maxItems": MOST_LINKS, "description": "Primary sources to read next, best first" }
        },
        "required": ["about", "question", "answer", "is_shown_in_the_source", "format", "ability", "source"]
    });
    tako_tool(ITEM_ADD, ABOUT, schema)
}
