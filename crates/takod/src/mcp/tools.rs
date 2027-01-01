use std::path::{Path, PathBuf};
use std::sync::Arc;

use rmcp::model::{CallToolResult, ContentBlock, JsonObject, MetaObject, Tool};
use serde::Deserialize;
use serde_json::{Value, json};
use tako_protocol::arm::ArmId;
use tako_protocol::index::{CodeHit, CodeSearchParams, DocHit, DocKind, RootKind, RootState};

use super::bot_tools::{self, Reach};
use super::learner_get;
use super::notes::{self, NotesFor};
use super::output::{self, Around, Listing};
use super::token::Grant;
use super::{
    blank, coach_tools, concepts, evidence, history, item_add, loop_tools, map, pretest,
    scribe_tools,
};
use crate::daemon::Daemon;
use crate::index::{self, best_line};
use crate::rules::of_arm::ReadRules;

pub const SEARCH: &str = "search";
pub const READ: &str = "read";
pub const READING_TOOLS: [&str; 4] = [SEARCH, READ, history::HISTORY, learner_get::LEARNER_GET];
pub const ARM_DOC_KINDS: [DocKind; 2] = [DocKind::Note, DocKind::Knowledge];

const SEARCH_ABOUT: &str = "Search tako's knowledge library, notes, and knowledge files, or the code in the library. Returns titles, paths, and short snippets. Call read on a path for the whole file.";
const NO_LIBRARY: &str = "Your file doesn't give you the knowledge library.";
const READ_ABOUT: &str = "Read one file that a search result named. Long files come in parts: call again with the offset the result gives.";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchKind {
    #[default]
    Docs,
    Code,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SearchArgs {
    pub query: String,
    #[serde(default)]
    pub kind: SearchKind,
    pub limit: Option<u32>,
    #[serde(default)]
    pub offset: usize,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadArgs {
    pub path: PathBuf,
    #[serde(default)]
    pub offset: usize,
}

pub fn list(daemon: &Daemon, grant: &Grant) -> Vec<Tool> {
    let mut tools: Vec<Tool> = [search_tool(), read_tool()]
        .into_iter()
        .map(|tool| with_the_profiles_meta(tool, grant))
        .collect();
    if let Some(bot) = bot_tools::caller(daemon, &grant.arm) {
        let own = bot_tools::own().into_iter();
        tools.extend(own.map(|tool| with_the_profiles_meta(tool, grant)));
        tools.extend(loop_tools::list(daemon, &grant.arm));
        tools.retain(|tool| bot_tools::may_call(&bot, &tool.name));
        return tools;
    }
    tools.push(learner_get::tool());
    tools.extend(history::list(daemon, &grant.arm));
    tools.extend(loop_tools::list(daemon, &grant.arm));
    tools.extend(coach_tools::list(daemon, &grant.arm));
    tools.extend(pretest::list(daemon, &grant.arm));
    tools.extend(scribe_tools::list(daemon, &grant.arm));
    tools
}

fn search_tool() -> Tool {
    let schema = json!({
        "type": "object",
        "properties": {
            "query": { "type": "string", "description": "Words to look for" },
            "kind": { "type": "string", "enum": ["docs", "code"], "description": "docs: the knowledge library's docs, notes, and knowledge files. code: every file in the knowledge library. Default docs" },
            "limit": { "type": "integer", "minimum": 1, "description": "Most results to return. Default 20" },
            "offset": { "type": "integer", "minimum": 0, "description": "Results to skip. A list that was cut says which offset comes next. Default 0" }
        },
        "required": ["query"]
    });
    Tool::new(SEARCH, SEARCH_ABOUT, schema_object(schema))
}

fn with_the_profiles_meta(tool: Tool, grant: &Grant) -> Tool {
    if grant.search_tools_meta.is_empty() {
        tool
    } else {
        tool.with_meta(MetaObject(grant.search_tools_meta.clone()))
    }
}

fn read_tool() -> Tool {
    let schema = json!({
        "type": "object",
        "properties": {
            "path": { "type": "string", "description": "The absolute path from a search result" },
            "offset": { "type": "integer", "minimum": 0, "description": "The character to start at. Default 0" }
        },
        "required": ["path"]
    });
    Tool::new(READ, READ_ABOUT, schema_object(schema))
}

pub fn schema_object(schema: Value) -> Arc<JsonObject> {
    match schema {
        Value::Object(object) => Arc::new(object),
        _ => Arc::new(JsonObject::new()),
    }
}

pub async fn call(
    daemon: Arc<Daemon>,
    arm: &ArmId,
    name: &str,
    arguments: Option<JsonObject>,
) -> CallToolResult {
    let arguments = Value::Object(arguments.unwrap_or_default());
    let bot = bot_tools::caller(&daemon, arm);
    let outcome = match name {
        _ if bot.is_some_and(|bot| !bot_tools::may_call(&bot, name)) => Err(no_such_tool(name)),
        bot_tools::DONE => bot_tools::done(&daemon, arm, arguments),
        bot_tools::ASK => bot_tools::ask(&daemon, arm, arguments),
        bot_tools::LOOP_RUN => bot_tools::loop_run(&daemon, arm, arguments).await,
        bot_tools::PULL_REQUEST_READ => bot_tools::pull_request_read(&daemon, arm, arguments).await,
        name if bot_tools::MEMORY_TOOLS.contains(&name) => {
            bot_tools::memory(&daemon, arm, name, arguments).await
        }
        bot_tools::CHECK_LOG => bot_tools::check_log(&daemon, arm, arguments).await,
        SEARCH => match serde_json::from_value(arguments) {
            Ok(args) => search(daemon, arm, args).await,
            Err(error) => Err(format!("The search arguments are wrong: {error}.")),
        },
        READ => match serde_json::from_value(arguments) {
            Ok(args) => read(daemon, arm, args).await,
            Err(error) => Err(format!("The read arguments are wrong: {error}.")),
        },
        history::HISTORY => history::read(daemon, arm, arguments).await,
        learner_get::LEARNER_GET => learner_get::read(daemon, arm, arguments).await,
        loop_tools::CONCEPT_TAG => concepts::tag(daemon, arm, arguments).await,
        loop_tools::QUESTION_ASK => coach_tools::ask(&daemon, arm, arguments),
        loop_tools::PRETEST_ASK => pretest::ask(&daemon, arm, arguments),
        loop_tools::MAP_SET => map::set(&daemon, arm, arguments),
        loop_tools::GUESS_JUDGE => coach_tools::judge(&daemon, arm, arguments).await,
        loop_tools::ANSWER_CHECK => coach_tools::check(&daemon, arm, arguments),
        loop_tools::EVIDENCE_ADD => evidence::add(&daemon, arm, arguments),
        loop_tools::ITEM_ADD => item_add::add(&daemon, arm, arguments).await,
        loop_tools::BLANK_LEAVE => blank::leave(&daemon, arm, arguments),
        loop_tools::STEP_ADD => loop_tools::add_step(&daemon, arm, arguments),
        loop_tools::RESULT_SET => loop_tools::set_result(&daemon, arm, arguments),
        _ => Err(no_such_tool(name)),
    };
    match outcome {
        Ok(text) => CallToolResult::success(vec![ContentBlock::text(text)]),
        Err(text) => CallToolResult::error(vec![ContentBlock::text(text)]),
    }
}

fn no_such_tool(name: &str) -> String {
    format!("tako has no tool named {name}.")
}

async fn search(daemon: Arc<Daemon>, arm: &ArmId, args: SearchArgs) -> Result<String, String> {
    let arm = arm.clone();
    let searcher = Arc::clone(&daemon);
    let (query, offset) = (args.query.clone(), args.offset);
    let Found { above, hits } =
        tokio::task::spawn_blocking(move || run_search(&searcher, &arm, &args))
            .await
            .map_err(|error| error.to_string())??;
    let still_indexing = still_indexing(&indexing_roots(&daemon));
    if hits.is_empty() {
        return Ok(format!("No results for \"{query}\".{still_indexing}"));
    }
    let listing = Listing {
        tool: SEARCH,
        above: &above,
        between: "\n\n",
        below: &still_indexing,
    };
    Ok(listing.page(&hits, offset))
}

struct Found {
    above: String,
    hits: Vec<String>,
}

fn run_search(daemon: &Daemon, arm: &ArmId, args: &SearchArgs) -> Result<Found, String> {
    let rules = ReadRules::of(daemon, arm);
    let reach = Reach::of(daemon, arm);
    let failed = |error: index::StoreError| format!("The search failed: {error}");
    match args.kind {
        SearchKind::Docs => {
            let blocks = notes::blocks()?;
            let docs = NotesFor::arm(daemon, arm)
                .search(daemon, &args.query, args.limit)
                .map_err(failed)?;
            let known_values = daemon.secret_values();
            let mut above = String::new();
            let mut tako_docs = Vec::new();
            for doc in docs
                .iter()
                .filter(|doc| rules.why_not(&doc.hit.path).is_none())
            {
                if doc.hit.kind != DocKind::Note {
                    tako_docs.push(doc_hit_text(&doc.hit));
                } else if let Some(text) = notes::found(&blocks, doc, &args.query, &known_values) {
                    above = format!("{}\n\n", blocks.first_line());
                    tako_docs.push(text);
                }
            }
            let library_docs = if reach.library {
                library_docs(daemon, &rules, args).map_err(failed)?
            } else {
                Vec::new()
            };
            Ok(Found {
                above,
                hits: in_turns(tako_docs, library_docs, most_hits(args.limit)),
            })
        }
        SearchKind::Code if !reach.library => Err(NO_LIBRARY.to_string()),
        SearchKind::Code => {
            let params = CodeSearchParams {
                query: args.query.clone(),
                limit: args.limit,
                by_meaning: true,
                ..CodeSearchParams::default()
            };
            let hits = library_hits(daemon, &rules, &params).map_err(failed)?;
            Ok(Found {
                above: String::new(),
                hits: hits.iter().map(code_hit_text).collect(),
            })
        }
    }
}

fn library_docs(
    daemon: &Daemon,
    rules: &ReadRules,
    args: &SearchArgs,
) -> Result<Vec<String>, index::StoreError> {
    let params = CodeSearchParams {
        query: args.query.clone(),
        lang: Some(index::MARKDOWN.to_string()),
        limit: args.limit,
        by_meaning: true,
        ..CodeSearchParams::default()
    };
    let mut hits = library_hits(daemon, rules, &params)?;
    best_line::fill(&args.query, &mut hits, &daemon.secret_values());
    Ok(hits.iter().map(library_doc_text).collect())
}

fn library_hits(
    daemon: &Daemon,
    rules: &ReadRules,
    params: &CodeSearchParams,
) -> Result<Vec<CodeHit>, index::StoreError> {
    let home = &daemon.config().home;
    let home = home.canonicalize().unwrap_or_else(|_| home.clone());
    let mut hits = daemon.find_code(params)?;
    hits.retain(|hit| !hit.path.starts_with(&home) && rules.why_not(&hit.path).is_none());
    Ok(hits)
}

fn in_turns(first: Vec<String>, second: Vec<String>, most: usize) -> Vec<String> {
    let (mut first, mut second) = (first.into_iter(), second.into_iter());
    let mut mixed = Vec::new();
    loop {
        let pair = [first.next(), second.next()];
        if pair.iter().all(Option::is_none) {
            break;
        }
        mixed.extend(pair.into_iter().flatten());
    }
    mixed.truncate(most);
    mixed
}

fn most_hits(asked: Option<u32>) -> usize {
    usize::try_from(index::search::limit(asked)).unwrap_or(usize::MAX)
}

fn library_doc_text(hit: &CodeHit) -> String {
    let place = format!("{}:{}-{}", hit.path.display(), hit.start_line, hit.end_line);
    let snippet = hit.text.as_deref().unwrap_or_default();
    format!("{place} (library)\n{snippet}")
}

fn doc_hit_text(hit: &DocHit) -> String {
    format!(
        "{}\n{} ({})\n{}",
        hit.title,
        hit.path.display(),
        hit.kind.as_str(),
        hit.snippet
    )
}

fn code_hit_text(hit: &CodeHit) -> String {
    let place = format!("{}:{}-{}", hit.path.display(), hit.start_line, hit.end_line);
    let lang = hit.lang.as_deref().unwrap_or("text");
    let symbol = hit.symbol.as_ref().map(|symbol| format!(" {symbol}"));
    let how = if hit.by_meaning {
        ", found by meaning"
    } else {
        ""
    };
    format!("{place}{} ({lang}{how})", symbol.unwrap_or_default())
}

fn indexing_roots(daemon: &Daemon) -> Vec<PathBuf> {
    daemon
        .index_status()
        .roots
        .into_iter()
        .filter(|root| root.kind == RootKind::Library && root.state == RootState::Indexing)
        .map(|root| root.root)
        .collect()
}

fn still_indexing(indexing: &[PathBuf]) -> String {
    if indexing.is_empty() {
        return String::new();
    }
    let names: Vec<String> = indexing
        .iter()
        .map(|root| root.display().to_string())
        .collect();
    format!(
        "\n\nStill indexing, so results may be missing: {}.",
        names.join(", ")
    )
}

async fn read(daemon: Arc<Daemon>, arm: &ArmId, args: ReadArgs) -> Result<String, String> {
    let arm = arm.clone();
    let home = daemon.config().home.clone();
    let roots: Vec<PathBuf> = daemon
        .index_status()
        .roots
        .into_iter()
        .map(|root| root.root)
        .collect();
    tokio::task::spawn_blocking(move || {
        if let Some(why) = ReadRules::of(&daemon, &arm).why_not(&args.path) {
            return Err(why);
        }
        let path = readable_path(&home, &roots, &args.path)?;
        if is_a_note(&home, &path) {
            return read_note(&daemon, &arm, &path, &args);
        }
        if !Reach::of(&daemon, &arm).library {
            return Err(NO_LIBRARY.to_string());
        }
        read_file(&path, &args)
    })
    .await
    .map_err(|error| error.to_string())?
}

fn read_file(path: &Path, args: &ReadArgs) -> Result<String, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("Can't read {}: {error}.", args.path.display()))?;
    let whole = Around {
        tool: READ,
        ..Around::default()
    };
    Ok(output::part(&text, args.offset, &whole))
}

fn read_note(daemon: &Daemon, arm: &ArmId, path: &Path, args: &ReadArgs) -> Result<String, String> {
    let text = NotesFor::arm(daemon, arm)
        .whole_text(path, &daemon.secret_values())
        .ok_or_else(|| not_yours_to_read(&args.path))?;
    Ok(notes::part(&notes::blocks()?, &text, args.offset))
}

fn is_a_note(home: &Path, path: &Path) -> bool {
    home.canonicalize()
        .ok()
        .and_then(|home| index::doc_kind(path.strip_prefix(home).ok()?))
        == Some(DocKind::Note)
}

fn not_yours_to_read(asked: &Path) -> String {
    format!(
        "{} isn't in tako's knowledge library or notes.",
        asked.display()
    )
}

pub fn readable_path(home: &Path, roots: &[PathBuf], asked: &Path) -> Result<PathBuf, String> {
    let refused = || not_yours_to_read(asked);
    if !asked.is_absolute() {
        return Err(refused());
    }
    let path = asked.canonicalize().map_err(|_| refused())?;
    let home = home.canonicalize().map_err(|_| refused())?;
    if let Ok(relative) = path.strip_prefix(&home) {
        return is_arm_doc(relative).then_some(path).ok_or_else(refused);
    }
    let in_a_root = roots
        .iter()
        .filter_map(|root| root.canonicalize().ok())
        .any(|root| root != home && path.starts_with(&root));
    in_a_root.then_some(path).ok_or_else(refused)
}

fn is_arm_doc(relative: &Path) -> bool {
    index::doc_kind(relative).is_some_and(|kind| ARM_DOC_KINDS.contains(&kind))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::config::Config;
    use crate::mcp::learner_get::LEARNER_GET;
    use crate::mcp::token::grant_for;

    struct Folders {
        home: tempfile::TempDir,
        library: tempfile::TempDir,
    }

    fn folders() -> Folders {
        let folders = Folders {
            home: tempfile::tempdir().unwrap(),
            library: tempfile::tempdir().unwrap(),
        };
        let home = folders.home.path();
        for (path, text) in [
            ("notes/oauth.md", "# OAuth"),
            ("memory/inbox/MEMORY.md", "# Inbox"),
            ("settings.yaml", "theme: dark"),
        ] {
            fs::create_dir_all(home.join(path).parent().unwrap()).unwrap();
            fs::write(home.join(path), text).unwrap();
        }
        fs::write(folders.library.path().join("guide.md"), "# Guide").unwrap();
        folders
    }

    fn readable(folders: &Folders, path: &Path) -> Result<PathBuf, String> {
        let roots = [
            folders.home.path().to_path_buf(),
            folders.library.path().to_path_buf(),
        ];
        readable_path(folders.home.path(), &roots, path)
    }

    #[test]
    fn an_arm_reads_a_note() {
        let folders = folders();
        assert!(readable(&folders, &folders.home.path().join("notes/oauth.md")).is_ok());
    }

    #[test]
    fn an_arm_reads_a_library_file() {
        let folders = folders();
        assert!(readable(&folders, &folders.library.path().join("guide.md")).is_ok());
    }

    #[test]
    fn an_arm_cant_read_bot_memory() {
        let folders = folders();
        let memory = folders.home.path().join("memory/inbox/MEMORY.md");
        assert!(readable(&folders, &memory).is_err());
    }

    #[test]
    fn an_arm_cant_read_other_files_in_the_tako_home() {
        let folders = folders();
        let settings = folders.home.path().join("settings.yaml");
        assert!(readable(&folders, &settings).is_err());
    }

    #[test]
    fn a_path_outside_the_roots_is_refused() {
        let folders = folders();
        let outside = tempfile::NamedTempFile::new().unwrap();
        assert!(readable(&folders, outside.path()).is_err());
    }

    #[test]
    fn dot_dot_cant_climb_out_of_a_root() {
        let folders = folders();
        let climb = folders
            .library
            .path()
            .join("..")
            .join(folders.home.path().file_name().unwrap())
            .join("settings.yaml");
        assert!(readable(&folders, &climb).is_err());
    }

    #[test]
    fn a_relative_path_is_refused() {
        let folders = folders();
        assert!(readable(&folders, Path::new("notes/oauth.md")).is_err());
    }

    #[test]
    fn search_and_read_carry_the_profiles_meta() {
        let mut grant = grant_for("fake-1");
        grant
            .search_tools_meta
            .insert("anthropic/alwaysLoad".to_string(), Value::Bool(true));
        let home = tempfile::tempdir().unwrap();
        let daemon = Daemon::new(Config::new(home.path().to_path_buf()));
        let tools = list(&daemon, &grant);
        let names: Vec<&str> = tools
            .iter()
            .filter(|tool| {
                let meta = tool.meta.as_ref();
                meta.is_some_and(|meta| meta.0["anthropic/alwaysLoad"] == true)
            })
            .map(|tool| tool.name.as_ref())
            .collect();
        assert_eq!(names, [SEARCH, READ]);
    }

    #[test]
    fn an_arm_with_no_loop_gets_no_loop_tools() {
        let home = tempfile::tempdir().unwrap();
        let daemon = Daemon::new(Config::new(home.path().to_path_buf()));
        let names: Vec<String> = list(&daemon, &grant_for("fake-1"))
            .iter()
            .map(|tool| tool.name.to_string())
            .collect();
        assert_eq!(names, [SEARCH, READ, LEARNER_GET]);
    }

    fn texts(names: &[&str]) -> Vec<String> {
        names.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn notes_and_library_docs_take_turns() {
        let mixed = in_turns(texts(&["n1", "n2", "n3"]), texts(&["l1"]), 3);
        assert_eq!(mixed, ["n1", "l1", "n2"]);
    }

    #[test]
    fn says_when_a_source_is_still_indexing() {
        let text = still_indexing(&[PathBuf::from("/docs/api")]);
        assert!(
            text.ends_with("results may be missing: /docs/api."),
            "{text}"
        );
    }
}
