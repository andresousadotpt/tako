use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use serde::de::DeserializeOwned;
use tako_platform::sandbox::{self, Command, Sandbox, SandboxError, SandboxPolicy, SandboxState};
use tako_protocol::arm::ArmStarted;
use tako_protocol::language_server::{
    CallDirection, CallsOf, ColoredName, CompletionAsked, CompletionRow, CompletionRowDocs,
    EditAction, EditSet, FilePlace, FileSymbol, Fix, Hint, LanguageServer, LanguageServerCalls,
    LanguageServerCallsParams, LanguageServerCanRenameParams, LanguageServerChoices,
    LanguageServerChoicesParams, LanguageServerChooseParams, LanguageServerColorsChanged,
    LanguageServerColorsParams, LanguageServerCompleteParams, LanguageServerCompletionDocsParams,
    LanguageServerEditParams, LanguageServerFindSymbolsParams, LanguageServerFixesParams,
    LanguageServerFoundSymbols, LanguageServerHintsChanged, LanguageServerHintsParams,
    LanguageServerHoverParams, LanguageServerMakeEditsParams, LanguageServerOpenParams,
    LanguageServerPlaces, LanguageServerPlacesParams, LanguageServerProblems,
    LanguageServerSameSymbolParams, LanguageServerSignatureParams, LanguageServerSymbolsParams,
    LineRange, PlaceKind, RunIn, ServerState, Signature, TextEdit, TextPlace, TextSpan,
};
use tako_protocol::{CallError, Client, method};
use tako_testkit::TempHome;
use tako_testkit::fake_language_server::FakeLanguageServer;
use takod::Config;

use crate::arms::{Arms, FakeAgent, params, write_agents};
use crate::{TestTakod, WAIT};

const ONE_TURN: &str = "steps:\n    - expect: initialize\n    - expect: session/new\n    - expect: session/prompt\n    - end_turn\n";
const POLL: Duration = Duration::from_millis(20);
const SERVER_TEMP_PREFIX: &str = "tako-language-server-";

pub struct Fakes<'a> {
    pub server: &'a Path,
    pub agent: &'a Path,
}

#[derive(Debug)]
struct RunsDirectly;

impl Sandbox for RunsDirectly {
    fn check(&self) -> SandboxState {
        SandboxState::Ready
    }

    fn wrap(&self, command: Command, _: &SandboxPolicy) -> Result<Command, SandboxError> {
        Ok(command)
    }

    fn failed_to_start(&self, _: &str) -> bool {
        false
    }
}

pub struct Editor {
    pub arms: Arms,
    pub rust: FakeLanguageServer,
    pub typescript: FakeLanguageServer,
    pub bin: tempfile::TempDir,
}

pub fn write(folder: &Path, path: &str, text: &str) {
    let path = folder.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

pub fn place(line: u32, column: u32) -> TextPlace {
    TextPlace { line, column }
}

fn path_with(bin: &Path) -> OsString {
    env::join_paths([bin, Path::new("/usr/bin"), Path::new("/bin")]).unwrap()
}

fn use_your_programs(config: &mut Config) {
    config.agent_env.launch_path = env::var_os("PATH").unwrap_or_default();
    config.sandbox = sandbox::of_this_system();
}

impl Editor {
    pub fn open(fakes: &Fakes<'_>, folder: &Path) -> Editor {
        Editor::open_with(fakes, folder, |_| {})
    }

    pub fn open_with_your_programs(fakes: &Fakes<'_>, folder: &Path) -> Editor {
        Editor::open_with(fakes, folder, use_your_programs)
    }

    pub fn open_your_home_with_your_programs(fakes: &Fakes<'_>, home: &Path) -> Editor {
        Editor::open_with(fakes, home, |config| {
            use_your_programs(config);
            config.agent_env.user_home = Some(home.to_path_buf());
        })
    }

    pub fn open_with(fakes: &Fakes<'_>, folder: &Path, change: impl FnOnce(&mut Config)) -> Editor {
        Editor::open_in_home(Arc::new(TempHome::new()), fakes, folder, change)
    }

    pub fn open_in_home(
        home: Arc<TempHome>,
        fakes: &Fakes<'_>,
        folder: &Path,
        change: impl FnOnce(&mut Config),
    ) -> Editor {
        let agent = FakeAgent {
            name: "fake",
            script: ONE_TURN,
            extra: "",
        };
        write_agents(home.path(), fakes.agent, &[agent]);
        let bin = tempfile::tempdir().unwrap();
        let install = |name| FakeLanguageServer::install(bin.path(), fakes.server, name).unwrap();
        let (rust, typescript) = (install("rust-analyzer"), install("tsc"));
        let takod = TestTakod::start_shared(home, |config| {
            config.shipped_agents = Vec::new();
            config.agent_env.launch_path = path_with(bin.path());
            config.language_servers.version = WAIT;
            config.sandbox = Arc::new(RunsDirectly);
            change(config);
        });
        Editor {
            arms: Arms::open(takod, &[folder]),
            rust,
            typescript,
            bin,
        }
    }

    pub fn app(&self) -> &Client {
        &self.arms.app
    }

    pub fn home(&self) -> &Path {
        self.arms.takod.home()
    }

    pub fn worktree_of_a_new_arm(&self) -> PathBuf {
        let arm = self.arms.start("fake", "Write code");
        let started: ArmStarted = self.arms.next_of(method::ARM_STARTED, &arm);
        self.arms.next(method::ARM_TURN_ENDED);
        started.worktree
    }

    pub fn choices(&self, path: &Path) -> LanguageServerChoices {
        self.app()
            .language_server_choices(&LanguageServerChoicesParams {
                session: self.arms.session.clone(),
                path: path.to_path_buf(),
            })
            .unwrap()
    }

    pub fn choose(&self, path: &Path, run_in: RunIn, repo_code: RunIn) -> LanguageServer {
        let digest = self.choices(path).digest;
        self.choose_with(path, run_in, repo_code, digest).unwrap()
    }

    pub fn choose_with(
        &self,
        path: &Path,
        run_in: RunIn,
        repo_code: RunIn,
        digest: String,
    ) -> Result<LanguageServer, CallError> {
        self.app()
            .choose_language_server(&LanguageServerChooseParams {
                session: self.arms.session.clone(),
                path: path.to_path_buf(),
                run_in,
                repo_code,
                digest,
            })
    }

    pub fn try_open(&self, path: &Path, version: i32) -> Result<LanguageServer, CallError> {
        self.app().open_text(&LanguageServerOpenParams {
            session: self.arms.session.clone(),
            path: path.to_path_buf(),
            version,
            text: fs::read_to_string(path).unwrap_or_default(),
        })
    }

    pub fn open_text(&self, path: &Path) -> LanguageServer {
        self.try_open(path, 1).unwrap()
    }

    pub fn open_running(&self, path: &Path) {
        if self.open_text(path).state != ServerState::Running {
            self.next_state(ServerState::Running);
        }
    }

    pub fn edit(
        &self,
        path: &Path,
        version: i32,
        edit: (usize, usize, &str),
    ) -> Result<(), CallError> {
        let (start, old_end, text) = edit;
        let edits = vec![TextEdit {
            start,
            old_end,
            text: text.to_string(),
        }];
        self.app()
            .edit_text(&LanguageServerEditParams {
                path: path.to_path_buf(),
                version,
                edits,
            })
            .map(drop)
    }

    pub fn definition(
        &self,
        path: &Path,
        version: i32,
        at: TextPlace,
    ) -> Result<Vec<FilePlace>, CallError> {
        let found = self.places(PlaceKind::Definition, path, version, at)?;
        Ok(found.places)
    }

    pub fn places(
        &self,
        kind: PlaceKind,
        path: &Path,
        version: i32,
        at: TextPlace,
    ) -> Result<LanguageServerPlaces, CallError> {
        let params = LanguageServerPlacesParams {
            path: path.to_path_buf(),
            version,
            at,
            kind,
        };
        let found = self.app().find_places(&params)?;
        assert_eq!(found.version, version);
        Ok(found)
    }

    pub fn hover(
        &self,
        path: &Path,
        version: i32,
        at: TextPlace,
    ) -> Result<Option<String>, CallError> {
        let params = LanguageServerHoverParams {
            path: path.to_path_buf(),
            version,
            at,
        };
        self.app().hover(&params).map(|hover| hover.text)
    }

    pub fn same_symbol(
        &self,
        path: &Path,
        version: i32,
        at: TextPlace,
    ) -> Result<Vec<TextSpan>, CallError> {
        let params = LanguageServerSameSymbolParams {
            path: path.to_path_buf(),
            version,
            at,
        };
        let found = self.app().same_symbol(&params)?;
        assert_eq!(found.version, version);
        Ok(found.spans)
    }

    pub fn symbols(&self, path: &Path, version: i32) -> Result<Vec<FileSymbol>, CallError> {
        let params = LanguageServerSymbolsParams {
            path: path.to_path_buf(),
            version,
        };
        let found = self.app().file_symbols(&params)?;
        assert_eq!(found.version, version);
        Ok(found.symbols)
    }

    pub fn find_symbols(&self, query: &str) -> Result<LanguageServerFoundSymbols, CallError> {
        let params = LanguageServerFindSymbolsParams {
            session: self.arms.session.clone(),
            query: query.to_string(),
        };
        self.app().find_symbols(&params)
    }

    pub fn complete(
        &self,
        path: &Path,
        version: i32,
        at: TextPlace,
        asked: CompletionAsked,
    ) -> Result<Vec<CompletionRow>, CallError> {
        let params = LanguageServerCompleteParams {
            path: path.to_path_buf(),
            version,
            at,
            asked,
        };
        let found = self.app().complete(&params)?;
        assert_eq!(found.version, version);
        Ok(found.rows)
    }

    pub fn completion_docs(
        &self,
        path: &Path,
        version: i32,
    ) -> Result<Vec<CompletionRowDocs>, CallError> {
        let params = LanguageServerCompletionDocsParams {
            path: path.to_path_buf(),
            version,
        };
        self.app().completion_docs(&params).map(|found| found.rows)
    }

    pub fn signature(
        &self,
        path: &Path,
        version: i32,
        at: TextPlace,
    ) -> Result<Option<Signature>, CallError> {
        let params = LanguageServerSignatureParams {
            path: path.to_path_buf(),
            version,
            at,
        };
        let found = self.app().signature(&params)?;
        assert_eq!(found.version, version);
        Ok(found.signature)
    }

    pub fn fixes(&self, path: &Path, version: i32, span: TextSpan) -> Result<Vec<Fix>, CallError> {
        let params = LanguageServerFixesParams {
            path: path.to_path_buf(),
            version,
            span,
        };
        self.app().find_fixes(&params).map(|found| found.fixes)
    }

    pub fn can_rename(
        &self,
        path: &Path,
        version: i32,
        at: TextPlace,
    ) -> Result<TextSpan, CallError> {
        let params = LanguageServerCanRenameParams {
            path: path.to_path_buf(),
            version,
            at,
        };
        let found = self.app().can_rename(&params)?;
        assert_eq!(found.version, version);
        Ok(found.name)
    }

    pub fn make_edits(
        &self,
        path: &Path,
        version: i32,
        action: EditAction,
    ) -> Result<EditSet, CallError> {
        let params = LanguageServerMakeEditsParams {
            path: path.to_path_buf(),
            version,
            action,
        };
        self.app().make_edits(&params)
    }

    pub fn calls(
        &self,
        path: &Path,
        version: i32,
        of: CallsOf,
        direction: CallDirection,
    ) -> Result<LanguageServerCalls, CallError> {
        let params = LanguageServerCallsParams {
            path: path.to_path_buf(),
            version,
            of,
            direction,
        };
        let found = self.app().find_calls(&params)?;
        assert_eq!(found.version, version);
        Ok(found)
    }

    pub fn hints(
        &self,
        path: &Path,
        version: i32,
        lines: LineRange,
    ) -> Result<Vec<Hint>, CallError> {
        let params = LanguageServerHintsParams {
            path: path.to_path_buf(),
            version,
            lines,
        };
        let found = self.app().find_hints(&params)?;
        assert_eq!(found.version, version);
        Ok(found.hints)
    }

    pub fn colors(
        &self,
        path: &Path,
        version: i32,
        lines: LineRange,
    ) -> Result<Vec<ColoredName>, CallError> {
        let params = LanguageServerColorsParams {
            path: path.to_path_buf(),
            version,
            lines,
        };
        let found = self.app().find_colors(&params)?;
        assert_eq!(found.version, version);
        Ok(found.names)
    }

    pub fn color_changes_within(&self, time: Duration) -> Vec<LanguageServerColorsChanged> {
        self.heard_within(time, method::LANGUAGE_SERVER_COLORS_CHANGED)
    }

    pub fn hint_changes_within(&self, time: Duration) -> Vec<LanguageServerHintsChanged> {
        self.heard_within(time, method::LANGUAGE_SERVER_HINTS_CHANGED)
    }

    fn heard_within<T: DeserializeOwned>(&self, time: Duration, method: &str) -> Vec<T> {
        let heard = self.app().notifications();
        let ends = Instant::now() + time;
        std::iter::from_fn(|| {
            let left = ends.saturating_duration_since(Instant::now());
            heard.recv_timeout(left).ok()
        })
        .filter(|heard| heard.method == method)
        .map(|heard| params(&heard))
        .collect()
    }

    pub fn next_state(&self, state: ServerState) -> LanguageServer {
        let is_it = |shown: &LanguageServer| shown.state == state;
        let changed = self.arms.next_where(|notification| {
            notification.method == method::LANGUAGE_SERVER_CHANGED && is_it(&params(notification))
        });
        params(&changed)
    }

    pub fn next_problems(&self) -> LanguageServerProblems {
        params(&self.arms.next(method::LANGUAGE_SERVER_PROBLEMS))
    }
}

pub fn wait_until(what: &str, is_true: impl Fn() -> bool) {
    let started = Instant::now();
    while !is_true() {
        assert!(started.elapsed() < WAIT, "not in time: {what}");
        thread::sleep(POLL);
    }
}

pub fn is_alive(process: &serde_json::Value) -> bool {
    let process = libc::pid_t::try_from(process.as_i64().unwrap()).unwrap();
    unsafe { libc::kill(process, 0) == 0 }
}

pub fn written_by_the_repos_code(repo: &Path, name: &str) -> Option<String> {
    let repo = fs::canonicalize(repo).ok()?;
    let first_line = format!("{}\n", repo.display());
    fs::read_dir(env::temp_dir())
        .ok()?
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with(SERVER_TEMP_PREFIX)
        })
        .filter_map(|entry| fs::read_to_string(entry.path().join("tmp").join(name)).ok())
        .find_map(|text| text.strip_prefix(&first_line).map(str::to_string))
}
