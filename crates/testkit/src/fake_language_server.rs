mod calls;
mod colors;
mod edits;
mod framing;
mod hints;
mod refactorings;
mod renames;
mod server;
mod text;

use std::fs::{self, OpenOptions};
use std::io::{self, BufRead, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub use self::edits::{COMMAND, FIX, FIX_IN_ANOTHER_FILE, FIX_OUTSIDE, FIX_WITH_A_COMMAND};
pub use self::refactorings::{EXTRACT, MOVE_TO_A_FILE};

pub const CRASHES_WHEN_OPEN: &str = "crash_when_open";
pub const CRASHES_ON_HOVER: &str = "crash_on_hover";
pub const NEVER_ANSWERS: &str = "never_answers";
pub const INCOMPLETE: &str = "in";
pub const HAS_NO_DEFINITION: &str = "no_definition";
pub const PROBLEM: &str = "a_problem";
pub const PROBLEM_CODE: u32 = 2304;
pub const FIXED: &str = "fixed";
pub const CANT_FORMAT: &str = "a_syntax_error";
pub const SYNTAX_ERROR_CODE: &str = "syntax-error";
pub const NAME_ELSEWHERE: &str = "// elsewhere: ";
pub const OUTSIDE_THE_REPO: &str = "/elsewhere/src/lib.rs";
pub const FROM_THE_LIBRARY: &str = "library_name";
pub const IN_FILES_OUTSIDE: &str = "outside_name";
pub const READ_FROM_AN_OLD_TEXT: &str = "stale_name";
pub const CHANGES_A_FILE_ONCE: &str = "busy_name";
pub const CHANGES_A_FILE_EVERY_TIME: &str = "always_busy_name";
pub const CHANGES_THE_HINTS: &str = "new_hints";
pub const CHANGES_THE_COLORS: &str = "new_colors";
pub const REFUSES_HINTS: &str = "no_hints";
pub const REFUSES_COLORS: &str = "no_colors";
pub const HINT_WITH_A_LINE_BREAK: &str = "long_type";
pub const LAST_WORDS: &str = "The fake server broke.";
pub const STARTED: &str = "started";

const LOG: &str = "log.jsonl";
const BEHAVIOR: &str = "behavior.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Behavior {
    pub version: String,
    pub reads_the_repo_for_ms: u64,
    pub ignores_symbol_searches: bool,
}

impl Default for Behavior {
    fn default() -> Behavior {
        Behavior {
            version: "Version 7.1.2".to_string(),
            reads_the_repo_for_ms: 0,
            ignores_symbol_searches: false,
        }
    }
}

pub struct FakeLanguageServer {
    folder: PathBuf,
}

impl FakeLanguageServer {
    pub fn install(bin: &Path, fake: &Path, name: &str) -> io::Result<FakeLanguageServer> {
        let folder = bin.join(format!("{name}-files"));
        fs::create_dir_all(&folder)?;
        let server = FakeLanguageServer {
            folder: folder.clone(),
        };
        server.behave(&Behavior::default())?;
        let script = format!(
            "#!/bin/sh\nexec '{}' '{}' \"$@\"\n",
            fake.display(),
            folder.display()
        );
        let program = bin.join(name);
        fs::write(&program, script)?;
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755))?;
        Ok(server)
    }

    pub fn behave(&self, behavior: &Behavior) -> io::Result<()> {
        fs::write(self.folder.join(BEHAVIOR), serde_json::to_string(behavior)?)
    }

    pub fn log(&self) -> Vec<Value> {
        let text = fs::read_to_string(self.folder.join(LOG)).unwrap_or_default();
        text.lines()
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect()
    }

    pub fn received(&self, method: &str) -> Vec<Value> {
        self.log()
            .into_iter()
            .filter(|entry| entry["method"] == method)
            .collect()
    }

    pub fn starts(&self) -> Vec<Value> {
        self.received(STARTED)
    }
}

struct Files {
    folder: PathBuf,
}

impl Files {
    fn behavior(&self) -> io::Result<Behavior> {
        let text = fs::read_to_string(self.folder.join(BEHAVIOR))?;
        Ok(serde_json::from_str(&text)?)
    }

    fn note(&self, method: &str, params: &Value) -> io::Result<()> {
        let entry = json!({ "method": method, "params": params, "process": std::process::id() });
        let mut log = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.folder.join(LOG))?;
        log.write_all(format!("{entry}\n").as_bytes())
    }
}

pub fn run(
    folder: &Path,
    args: &[String],
    input: impl BufRead,
    output: impl Write,
) -> io::Result<()> {
    let files = Files {
        folder: folder.to_path_buf(),
    };
    let behavior = files.behavior()?;
    if args.iter().any(|arg| arg == "--version") {
        println!("{}", behavior.version);
        return Ok(());
    }
    let started = json!({
        "args": args,
        "folder": std::env::current_dir()?,
        "path": std::env::var("PATH").unwrap_or_default(),
    });
    files.note(STARTED, &started)?;
    server::serve(&files, &behavior, input, output)
}
