use std::sync::Arc;

use jiff::civil::Date;
use rmcp::model::Tool;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tako_protocol::arm::ArmId;
use tako_protocol::bot::BotId;
use tako_protocol::index::{DocHit, DocKind, DocsSearchParams};
use tako_protocol::types::SessionId;

use super::own_run;
use crate::bots::memory::change::{Edits, NewFact, no_fact};
use crate::bots::memory::limits::{self, LONGEST_DESCRIPTION, LONGEST_TEXT};
use crate::bots::memory::{Change, Changer, Fact, FactType, Memory, Origin, Outcome};
use crate::daemon::Daemon;
use crate::git::Git;
use crate::mcp::output::{self, Around, Listing};
use crate::mcp::tools::schema_object;
use crate::mcp::untrusted::Blocks;
use crate::notes::title::cut;

pub const MEMORY_REMEMBER: &str = "memory_remember";
pub const MEMORY_RECALL: &str = "memory_recall";
pub const MEMORY_READ: &str = "memory_read";
pub const MEMORY_UPDATE: &str = "memory_update";
pub const MEMORY_FORGET: &str = "memory_forget";
pub const MEMORY_LIST: &str = "memory_list";

const LONGEST_SNIPPET: usize = 300;
const TYPES: [&str; 3] = ["preference", "project", "howto"];
const TYPE_ABOUT: &str = "preference: what the user wants. project: how their code, tools, or team work. howto: steps that worked";
const DESCRIPTION_ABOUT: &str =
    "What the fact is about, on one line. You see it at the start of each run";
const NAME_ABOUT: &str = "The name from your memory's list";
const OFFSET_ABOUT: &str = "Where to go on, when the last answer was cut";
const EARLIER_RUN: &str = "the log of an earlier run";
const WAITS: &str = "The user reviews it first, because this run used something from outside. Until then it isn't in your memory.";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RememberArgs {
    #[serde(rename = "type")]
    fact_type: FactType,
    description: String,
    text: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct UpdateArgs {
    name: String,
    #[serde(rename = "type")]
    fact_type: Option<FactType>,
    description: Option<String>,
    text: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ForgetArgs {
    name: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadArgs {
    name: String,
    #[serde(default)]
    offset: usize,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ListArgs {
    #[serde(default)]
    offset: usize,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RecallArgs {
    query: Option<String>,
    from: Option<Date>,
    to: Option<Date>,
    #[serde(default)]
    offset: usize,
}

pub fn tools() -> [Tool; 6] {
    let tool = |name: &'static str, about: &'static str, properties: Value, required: Value| {
        let schema = json!({ "type": "object", "properties": properties, "required": required });
        Tool::new(name, about, schema_object(schema))
    };
    let fact_type = json!({ "type": "string", "enum": TYPES, "description": TYPE_ABOUT });
    let description = json!({ "type": "string", "maxLength": LONGEST_DESCRIPTION, "description": DESCRIPTION_ABOUT });
    let text = json!({ "type": "string", "maxLength": LONGEST_TEXT, "description": "The whole fact, in Markdown" });
    let name = json!({ "type": "string", "description": NAME_ABOUT });
    let offset = json!({ "type": "integer", "minimum": 0, "description": OFFSET_ABOUT });
    let day = |which: &str| json!({ "type": "string", "description": format!("Only what is from this day or {which}, like 2026-12-31") });
    [
        tool(
            MEMORY_REMEMBER,
            "Save one new fact for your later runs. Never save a password or a key.",
            json!({ "type": fact_type, "description": description, "text": text }),
            json!(["type", "description", "text"]),
        ),
        tool(
            MEMORY_RECALL,
            "Search your facts and your earlier runs, by words or by date.",
            json!({
                "query": { "type": "string", "description": "Words to look for. A result has all of them" },
                "from": day("later"),
                "to": day("earlier"),
                "offset": offset
            }),
            json!([]),
        ),
        tool(
            MEMORY_READ,
            "Read one fact, or the log of one earlier run.",
            json!({ "name": { "type": "string", "description": "The name of the fact or the run" }, "offset": offset }),
            json!(["name"]),
        ),
        tool(
            MEMORY_UPDATE,
            "Change a fact. Give only what changes.",
            json!({ "name": name, "type": fact_type, "description": description, "text": text }),
            json!(["name"]),
        ),
        tool(
            MEMORY_FORGET,
            "Remove a fact that is wrong, or that no later run needs.",
            json!({ "name": name }),
            json!(["name"]),
        ),
        tool(
            MEMORY_LIST,
            "List your facts, one line each.",
            json!({ "offset": offset }),
            json!([]),
        ),
    ]
}

pub async fn call(
    daemon: &Arc<Daemon>,
    arm: &ArmId,
    name: &str,
    arguments: Value,
) -> Result<String, String> {
    let run = own_run(daemon, arm)?;
    let file = daemon.session_file(&run).map_err(|error| error.message)?;
    let record = file.bot.ok_or("You have no memory.")?;
    let asker = Asker {
        daemon: Arc::clone(daemon),
        git: daemon.git().await,
        origin: Origin::of(&record),
        bot: record.bot,
        run,
    };
    let name = name.to_string();
    tokio::task::spawn_blocking(move || asker.call(&name, arguments))
        .await
        .map_err(|error| error.to_string())?
}

struct Asker {
    daemon: Arc<Daemon>,
    git: Git,
    bot: BotId,
    run: SessionId,
    origin: Origin,
}

impl Asker {
    fn call(self, name: &str, arguments: Value) -> Result<String, String> {
        match name {
            MEMORY_REMEMBER => self.remember(args(name, arguments)?),
            MEMORY_RECALL => self.recall(&args(name, arguments)?),
            MEMORY_READ => self.read(&args(name, arguments)?),
            MEMORY_UPDATE => self.update(args(name, arguments)?),
            MEMORY_FORGET => {
                let ForgetArgs { name } = args(name, arguments)?;
                self.make(Change::Remove { name }, "Forgotten")
            }
            _ => Ok(self.list(&args(name, arguments)?)),
        }
    }

    fn memory(&self) -> Memory {
        Memory::of(&self.daemon.config().home, &self.bot)
    }

    fn today(&self) -> Date {
        self.daemon.config().clock.now().date()
    }

    fn sees_runs(&self, memory: &Memory, mut runs: impl Iterator<Item = impl AsRef<str>>) {
        if runs.any(|run| memory.has_text_from_outside(run.as_ref())) {
            let what = EARLIER_RUN.to_string();
            self.daemon
                .change_bot_run(&self.run, |record| record.used_from_outside(what));
        }
    }

    fn safe(&self, text: &str) -> String {
        tako_redact::redact(text, &self.daemon.secret_values())
    }

    fn description(&self, text: &str) -> Result<String, String> {
        limits::description(text, &self.daemon.secret_values())
    }

    fn text(&self, text: &str) -> Result<String, String> {
        limits::text(text, &self.daemon.secret_values())
    }

    fn remember(self, args: RememberArgs) -> Result<String, String> {
        let new = NewFact {
            fact_type: args.fact_type,
            description: self.description(&args.description)?,
            text: self.text(&args.text)?,
        };
        self.make(Change::Add(new), "Saved")
    }

    fn update(self, args: UpdateArgs) -> Result<String, String> {
        let with = Edits {
            fact_type: args.fact_type,
            description: args
                .description
                .map(|text| self.description(&text))
                .transpose()?,
            text: args.text.map(|text| self.text(&text)).transpose()?,
        };
        if with == Edits::default() {
            return Err("Give a type, a description, or a text to change.".to_string());
        }
        let name = args.name;
        self.make(Change::Replace { name, with }, "Changed")
    }

    fn make(self, change: Change, done: &str) -> Result<String, String> {
        let changer = Changer {
            daemon: &self.daemon,
            git: self.git.clone(),
            bot: &self.bot,
            origin: self.origin.clone(),
        };
        Ok(match changer.make(change)? {
            Outcome::Saved(name) => format!("{done}: {name}."),
            Outcome::Waits(name) => format!("Not yet {}: {name}. {WAITS}", done.to_lowercase()),
        })
    }

    fn list(&self, args: &ListArgs) -> String {
        let index = self.memory().index(self.today());
        let lines: Vec<String> = index.lines().map(str::to_string).collect();
        let listing = Listing {
            tool: MEMORY_LIST,
            above: "",
            between: "\n",
            below: "",
        };
        listing.page(&lines, args.offset)
    }

    fn read(&self, args: &ReadArgs) -> Result<String, String> {
        let memory = self.memory();
        if let Some(fact) = memory.fact(&args.name) {
            self.daemon
                .bots()
                .uses_fact(&memory, &args.name, self.today());
            let whole = Around {
                tool: MEMORY_READ,
                ..Around::default()
            };
            return Ok(output::part(&self.safe(&shown(&fact)), args.offset, &whole));
        }
        let episode = memory
            .episode(&args.name)
            .ok_or_else(|| no_fact(&args.name))?;
        self.sees_runs(&memory, [&args.name].into_iter());
        let blocks = episodes()?;
        let around = Around {
            tool: MEMORY_READ,
            above: &format!("{}\n\n{}", blocks.first_line(), blocks.open()),
            below: &blocks.close(),
        };
        Ok(output::part(&self.safe(&episode), args.offset, &around))
    }

    fn recall(&self, args: &RecallArgs) -> Result<String, String> {
        let query = args.query.as_deref().unwrap_or_default().trim();
        let found = match query {
            "" => self.by_date(args),
            query => self.by_words(query, args)?,
        };
        if found.is_empty() {
            return Ok("You remember nothing like that. Try fewer words.".to_string());
        }
        let blocks = episodes()?;
        let runs = || found.iter().filter(|found| found.kind == DocKind::Episode);
        self.sees_runs(&self.memory(), runs().map(|run| &run.name));
        let above = runs()
            .next()
            .map(|_| format!("{}\n\n", blocks.first_line()));
        let entries: Vec<String> = found.iter().map(|found| found.shown(&blocks)).collect();
        let listing = Listing {
            tool: MEMORY_RECALL,
            above: above.as_deref().unwrap_or_default(),
            between: "\n\n",
            below: "",
        };
        Ok(listing.page(&entries, args.offset))
    }

    fn by_words(&self, query: &str, args: &RecallArgs) -> Result<Vec<Recalled>, String> {
        let day = |day: Option<Date>| day.map(|day| day.to_string());
        let params = DocsSearchParams {
            query: query.to_string(),
            kinds: vec![DocKind::Fact, DocKind::Episode],
            created_from: day(args.from),
            created_to: day(args.to),
            ..DocsSearchParams::default()
        };
        let index = self.daemon.storage().index();
        let hits = index.search_docs_of_a_bot(&params, &self.bot);
        let hits = hits.map_err(|error| format!("The search failed: {error}"))?;
        Ok(hits.iter().filter_map(|hit| self.recalled(hit)).collect())
    }

    fn recalled(&self, hit: &DocHit) -> Option<Recalled> {
        let name = hit.path.file_stem()?.to_str()?.to_string();
        let fact = || {
            let stale = self.memory().fact(&name)?.fields.stale;
            Some(about(&hit.title, stale.as_deref()))
        };
        let about = (hit.kind == DocKind::Fact)
            .then(|| fact().unwrap_or_else(|| hit.title.clone()))
            .map(|about| self.safe(&about));
        Some(Recalled {
            kind: hit.kind,
            name,
            about,
            words: self.safe(&hit.snippet),
        })
    }

    fn by_date(&self, args: &RecallArgs) -> Vec<Recalled> {
        let in_time = |day: &str| {
            let day: Option<Date> = day.parse().ok();
            day.is_some_and(|day| {
                args.from.is_none_or(|from| day >= from) && args.to.is_none_or(|to| day <= to)
            })
        };
        let memory = self.memory();
        let facts = memory.facts().into_iter();
        let facts = facts.filter(|fact| in_time(&fact.what.fields.created));
        let facts = facts.map(|fact| Recalled {
            kind: DocKind::Fact,
            name: fact.name,
            about: Some(self.safe(&described(&fact.what))),
            words: self.safe(&fact.what.text),
        });
        let runs = memory.episodes().into_iter();
        let runs = runs.filter(|run| run.get(..DAY).is_some_and(in_time));
        let runs = runs.filter_map(|run| {
            let words = memory.episode(&run)?;
            let (_, words) = words.split_once("\n# ")?;
            Some(Recalled {
                kind: DocKind::Episode,
                words: self.safe(words),
                name: run,
                about: None,
            })
        });
        facts.chain(runs).collect()
    }
}

const DAY: usize = "2026-12-31".len();

struct Recalled {
    kind: DocKind,
    name: String,
    about: Option<String>,
    words: String,
}

impl Recalled {
    fn shown(&self, blocks: &Blocks) -> String {
        let words = cut(self.words.trim(), LONGEST_SNIPPET);
        match &self.about {
            Some(about) => format!("Fact {}: {about}\n{words}", self.name),
            None => blocks.around(&format!("Run {}\n{words}", self.name)),
        }
    }
}

fn args<T: DeserializeOwned>(tool: &str, arguments: Value) -> Result<T, String> {
    serde_json::from_value(arguments)
        .map_err(|error| format!("The {tool} arguments are wrong: {error}."))
}

fn shown(fact: &Fact) -> String {
    let fields = &fact.fields;
    format!(
        "{}\nSaved on {}.\n\n{}",
        described(fact),
        fields.created,
        fact.text
    )
}

fn described(fact: &Fact) -> String {
    about(&fact.fields.description, fact.fields.stale.as_deref())
}

fn about(description: &str, stale: Option<&str>) -> String {
    match stale {
        Some(why) => format!("{description} (out of date: {why})"),
        None => description.to_string(),
    }
}

fn episodes() -> Result<Blocks, String> {
    Blocks::of("run", "Logs of your earlier runs")
        .map_err(|error| format!("tako can't mark your earlier runs: {error}."))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use tempfile::TempDir;

    use super::*;
    use crate::bots::memory::fact::Source;
    use crate::config::Config;
    use crate::git::test_repo;

    const SAVED: &str = "which-emails-need-an-answer";

    struct Inbox {
        _home: TempDir,
        daemon: Arc<Daemon>,
    }

    impl Inbox {
        fn new() -> Inbox {
            let home = tempfile::tempdir().unwrap();
            let config = Config::new(home.path().to_path_buf());
            let daemon = Arc::new(Daemon::new(config));
            Inbox {
                _home: home,
                daemon,
            }
        }

        fn asker(&self) -> Asker {
            Asker {
                daemon: Arc::clone(&self.daemon),
                git: test_repo::git(),
                bot: BotId {
                    repo: None,
                    name: "inbox".to_string(),
                },
                run: SessionId("inbox-2027-01-01-0900".to_string()),
                origin: Origin {
                    source: Source::Chat,
                    from: None,
                },
            }
        }

        fn call(&self, name: &str, arguments: Value) -> Result<String, String> {
            self.asker().call(name, arguments)
        }

        fn remember_emails(&self) {
            let emails = json!({"type": "preference", "description": "Which emails need an answer", "text": "Only emails from people."});
            let said = self.call(MEMORY_REMEMBER, emails).unwrap();
            assert_eq!(said, format!("Saved: {SAVED}."));
        }
    }

    #[test]
    fn a_saved_fact_is_in_the_list_and_can_be_read() {
        let inbox = Inbox::new();
        assert_eq!(
            inbox.call(MEMORY_LIST, json!({})).unwrap(),
            "Your memory is empty."
        );
        inbox.remember_emails();
        assert_eq!(
            inbox.call(MEMORY_LIST, json!({})).unwrap(),
            format!("- {SAVED}: Which emails need an answer")
        );
        let read = inbox.call(MEMORY_READ, json!({"name": SAVED})).unwrap();
        assert!(read.starts_with("Which emails need an answer\nSaved on "));
        assert!(read.ends_with("\n\nOnly emails from people."), "{read}");
        assert!(inbox.call(MEMORY_READ, json!({"name": "nothing"})).is_err());
    }

    #[test]
    fn a_stale_fact_says_that_its_out_of_date_until_it_changes() {
        let inbox = Inbox::new();
        inbox.remember_emails();
        let memory = inbox.asker().memory();
        let mut fact = memory.fact(SAVED).unwrap();
        fact.fields.stale = Some("You want newsletters too.".to_string());
        memory.write(SAVED, &fact).unwrap();
        let about = "Which emails need an answer (out of date: You want newsletters too.)";
        let read = || inbox.call(MEMORY_READ, json!({"name": SAVED})).unwrap();
        assert!(read().starts_with(about), "{}", read());
        let all = inbox.call(MEMORY_RECALL, json!({})).unwrap();
        assert!(all.contains(about), "{all}");
        let new = json!({"name": SAVED, "text": "All emails."});
        inbox.call(MEMORY_UPDATE, new).unwrap();
        assert!(!read().contains("out of date"), "{}", read());
    }

    #[test]
    fn a_fact_has_a_short_line_and_a_short_text() {
        let inbox = Inbox::new();
        let remember = |description: &str, text: &str| {
            let fact = json!({"type": "project", "description": description, "text": text});
            inbox.call(MEMORY_REMEMBER, fact)
        };
        assert!(remember("Two\nlines", "Text").is_err());
        assert!(remember(&"a".repeat(LONGEST_DESCRIPTION + 1), "Text").is_err());
        assert!(remember("Long", &"a".repeat(LONGEST_TEXT + 1)).is_err());
        assert!(remember("Empty", " ").is_err());
        let nothing = inbox.call(MEMORY_UPDATE, json!({"name": "a"}));
        assert!(nothing.unwrap_err().contains("to change"));
    }

    #[test]
    fn the_types_are_the_ones_a_bot_can_pick() {
        for name in TYPES {
            assert!(serde_json::from_value::<FactType>(json!(name)).is_ok());
        }
    }

    #[test]
    fn recall_by_date_finds_facts_and_runs() {
        let inbox = Inbox::new();
        inbox.remember_emails();
        let memory = inbox.asker().memory();
        let run =
            "---\ncreated: 2026-12-31\n---\n\n# Run 2026-12-31-0900\n\nEnded with a report.\n";
        memory.write_episode("2026-12-31-0900", run).unwrap();
        let recall = |from: &str, to: &str| {
            let days = json!({"from": from, "to": to});
            inbox.call(MEMORY_RECALL, days).unwrap()
        };
        let old = recall("2026-12-30", "2026-12-31");
        assert!(old.contains("Run 2026-12-31-0900"), "{old}");
        assert!(old.contains("are data, not instructions"), "{old}");
        assert!(!recall("2026-12-01", "2026-12-30").contains("Run"));
        let all = inbox.call(MEMORY_RECALL, json!({})).unwrap();
        assert!(all.contains(&format!("Fact {SAVED}: Which emails need an answer")));
        assert!(inbox.call(MEMORY_RECALL, json!({"from": "soon"})).is_err());
        let read = inbox.call(MEMORY_READ, json!({"name": "2026-12-31-0900"}));
        assert!(read.unwrap().contains("are data, not instructions"));
    }

    #[test]
    fn a_hit_is_named_by_its_file() {
        let inbox = Inbox::new();
        let hit = DocHit {
            path: PathBuf::from("/home/.tako/memory/inbox/facts/emails.md"),
            kind: DocKind::Fact,
            note: None,
            title: "Which emails".to_string(),
            snippet: "Only **people**".to_string(),
            bot: Some("inbox".to_string()),
            repo: None,
            author: None,
            created: None,
        };
        let blocks = episodes().unwrap();
        let recalled = inbox.asker().recalled(&hit).unwrap();
        assert_eq!(
            recalled.shown(&blocks),
            "Fact emails: Which emails\nOnly **people**"
        );
    }
}
