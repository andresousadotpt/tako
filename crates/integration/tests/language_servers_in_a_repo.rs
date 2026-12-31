use std::fs;
use std::path::{Path, PathBuf};

use tako_integration::arms::rpc_error;
use tako_integration::git::{git, repo_with_readme};
use tako_integration::language_servers::{Editor, Fakes, wait_until, write};
use tako_protocol::language_server::{
    Language, LanguageServerChoices, LanguageServerChoicesInARepo,
    LanguageServerChoicesInARepoParams, LanguageServerChooseInARepoParams, RunIn, ServerState,
};
use tako_protocol::storage::RepoId;
use tako_protocol::types::Empty;
use tako_protocol::{CallError, code};

const CODE: &str = "fn main() {}\n";
const TOOLCHAIN: &str = "rust-toolchain.toml";
const REMOTE: &str = "https://git.example.com/acme/api.git";
const EVERYWHERE: (RunIn, RunIn) = (RunIn::Everywhere, RunIn::Off);
const YOUR_FOLDER: (RunIn, RunIn) = (RunIn::YourFolder, RunIn::Off);
const OFF: (RunIn, RunIn) = (RunIn::Off, RunIn::Off);

struct Setup {
    editor: Editor,
    repo: tempfile::TempDir,
    code: PathBuf,
    id: RepoId,
}

fn clone_with(files: &[(&str, &str)]) -> tempfile::TempDir {
    let repo = repo_with_readme("# api\n");
    git(repo.path(), &["remote", "add", "origin", REMOTE]);
    write(repo.path(), "src/main.rs", CODE);
    for (path, text) in files {
        write(repo.path(), path, text);
    }
    repo
}

fn setup(files: &[(&str, &str)]) -> Setup {
    let repo = clone_with(files);
    let fakes = Fakes {
        server: Path::new(env!("CARGO_BIN_EXE_fake-language-server")),
        agent: Path::new(env!("CARGO_BIN_EXE_fake-agent")),
    };
    let editor = Editor::open(&fakes, repo.path());
    let listed = || editor.app().list_repos().unwrap().repos;
    wait_until("takod lists the repo", || !listed().is_empty());
    let id = listed().remove(0).repo;
    Setup {
        code: repo.path().join("src/main.rs"),
        editor,
        repo,
        id,
    }
}

impl Setup {
    fn runs_in_the_editor(&self) {
        self.editor.open_text(&self.code);
        self.editor.choose(&self.code, YOUR_FOLDER.0, YOUR_FOLDER.1);
        self.editor.next_state(ServerState::Running);
    }

    fn look_in(&self, repo: &str) -> Result<LanguageServerChoicesInARepo, CallError> {
        let params = LanguageServerChoicesInARepoParams {
            repo: RepoId(repo.to_string()),
            language: Language::Rust,
        };
        self.editor.app().language_server_choices_in_a_repo(&params)
    }

    fn look(&self) -> LanguageServerChoicesInARepo {
        self.look_in(&self.id.0).unwrap()
    }

    fn accepted(&self) -> (u32, usize) {
        let looked = self.look();
        let files = looked.choices.unwrap().program_files.len();
        (looked.accepted_files, files)
    }

    fn choices(&self) -> LanguageServerChoices {
        self.look().choices.expect("you chose nothing yet")
    }

    fn choose_with(&self, answers: (RunIn, RunIn), digest: &str) -> Result<Empty, CallError> {
        self.choose_in(&self.id.0, answers, digest)
    }

    fn choose_in(
        &self,
        repo: &str,
        answers: (RunIn, RunIn),
        digest: &str,
    ) -> Result<Empty, CallError> {
        let shown = self.editor.choices(&self.code);
        let shown = (
            shown.run_in.unwrap_or_default(),
            shown.repo_code.unwrap_or_default(),
        );
        self.choose_over(shown, repo, answers, digest)
    }

    fn choose_over(
        &self,
        (shown_run_in, shown_repo_code): (RunIn, RunIn),
        repo: &str,
        (run_in, repo_code): (RunIn, RunIn),
        digest: &str,
    ) -> Result<Empty, CallError> {
        let params = LanguageServerChooseInARepoParams {
            repo: RepoId(repo.to_string()),
            language: Language::Rust,
            run_in,
            repo_code,
            digest: digest.to_string(),
            shown_run_in,
            shown_repo_code,
        };
        self.editor.app().choose_language_server_in_a_repo(&params)
    }

    fn choose(&self, answers: (RunIn, RunIn)) {
        let digest = self.choices().digest;
        self.choose_with(answers, &digest).unwrap();
    }

    fn starts(&self) -> usize {
        self.editor.rust.starts().len()
    }
}

#[test]
fn a_language_has_a_choice_here_only_after_you_choose_in_the_editor() {
    let setup = setup(&[(TOOLCHAIN, "one")]);
    assert_eq!(setup.look(), LanguageServerChoicesInARepo::default());
    let digest = setup.editor.choices(&setup.code).digest;

    let refused = setup.choose_with(YOUR_FOLDER, &digest);

    assert_eq!(rpc_error(refused).message, "Choose in the editor first.");
    assert_eq!(setup.editor.choices(&setup.code).run_in, None);
}

#[test]
fn the_editor_and_the_repo_share_one_choice() {
    let setup = setup(&[(TOOLCHAIN, "one")]);
    setup.runs_in_the_editor();
    let looked = setup.look();
    assert_eq!(looked.accepted_files, 1);
    assert_eq!(looked.choices, Some(setup.editor.choices(&setup.code)));

    setup.choose(OFF);

    let off = setup.editor.next_state(ServerState::Off);
    assert_eq!(off.reason.as_deref(), Some("your_choice"));
    assert_eq!(setup.editor.choices(&setup.code).run_in, Some(RunIn::Off));
    setup.choose(EVERYWHERE);
    setup.editor.next_state(ServerState::Running);
}

#[test]
fn a_program_file_that_changed_needs_your_review_here_too() {
    let setup = setup(&[(TOOLCHAIN, "one")]);
    setup.runs_in_the_editor();
    let old = setup.choices().digest;
    write(setup.repo.path(), TOOLCHAIN, "two");
    setup.editor.next_state(ServerState::Changed);

    let refused = setup.choose_with(EVERYWHERE, &old);

    assert_eq!(rpc_error(refused).code, code::TRUST_CHANGED);
    assert_eq!(setup.accepted(), (0, 1));
    assert_eq!(setup.choices().run_in, Some(RunIn::YourFolder));
    assert_eq!(setup.starts(), 1);
    setup.choose(EVERYWHERE);
    setup.editor.next_state(ServerState::Running);
    assert_eq!(setup.accepted(), (1, 1));
}

#[test]
fn an_empty_program_file_you_never_saw_isnt_accepted() {
    let setup = setup(&[]);
    setup.runs_in_the_editor();
    assert_eq!(setup.accepted(), (0, 0));

    write(setup.repo.path(), ".cargo/config.toml", "");

    assert_eq!(setup.accepted(), (0, 1));
}

#[test]
fn a_choice_here_never_accepts_an_arms_program_files() {
    let setup = setup(&[]);
    setup.runs_in_the_editor();
    let worktree = setup.editor.worktree_of_a_new_arm();
    write(&worktree, "src/main.rs", CODE);
    write(&worktree, TOOLCHAIN, "from an arm");
    let opened = setup.editor.open_text(&worktree.join("src/main.rs"));
    assert_eq!(opened.reason.as_deref(), Some("arms_worktree"));

    setup.choose(EVERYWHERE);

    let changed = setup.editor.next_state(ServerState::Changed);
    assert_eq!(changed.worktree, worktree);
    assert_eq!(setup.starts(), 1);
}

#[test]
fn a_repo_you_dont_trust_starts_no_server_whatever_you_pick_here() {
    let setup = setup(&[]);
    setup.runs_in_the_editor();
    let server = r#"{"mcpServers": {"postgres": {"command": "postgres-mcp"}}}"#;
    write(setup.repo.path(), ".agents/mcp.json", server);
    let off = setup.editor.next_state(ServerState::Off);
    assert_eq!(off.reason.as_deref(), Some("untrusted"));

    setup.choose((RunIn::Everywhere, RunIn::Everywhere));

    let opened = setup.editor.open_text(&setup.code);
    assert_eq!(opened.reason.as_deref(), Some("untrusted"));
    assert_eq!(setup.starts(), 1);
}

#[test]
fn only_a_repo_of_yours_and_an_answer_that_fits_are_taken() {
    let setup = setup(&[]);
    setup.runs_in_the_editor();
    let digest = setup.choices().digest;
    for repo in ["git.example.com/acme/web", "../../../etc", ""] {
        assert_eq!(rpc_error(setup.look_in(repo)).code, code::NOT_FOUND);
        let refused = setup.choose_in(repo, OFF, &digest);
        assert_eq!(rpc_error(refused).code, code::NOT_FOUND);
    }
    let wider = setup.choose_with((RunIn::YourFolder, RunIn::Everywhere), &digest);
    assert_eq!(rpc_error(wider).code, code::INVALID_PARAMS);
}

#[test]
fn the_folder_you_used_last_that_still_has_the_repo_is_the_one_you_review() {
    let setup = setup(&[(TOOLCHAIN, "one")]);
    setup.runs_in_the_editor();
    let newer = clone_with(&[(TOOLCHAIN, "two")]);
    let app = setup.editor.app();
    app.open_session(vec![newer.path().to_path_buf()]).unwrap();
    wait_until("takod lists the second folder", || {
        app.list_repos().unwrap().repos[0].folders.len() == 2
    });
    assert_eq!(setup.accepted(), (0, 1));

    let other = "https://git.example.com/acme/other.git";
    git(newer.path(), &["remote", "set-url", "origin", other]);
    assert_eq!(setup.accepted(), (1, 1));

    fs::rename(setup.repo.path(), setup.repo.path().with_extension("gone")).unwrap();
    let gone = setup.look_in(&setup.id.0);
    fs::rename(setup.repo.path().with_extension("gone"), setup.repo.path()).unwrap();
    assert_eq!(rpc_error(gone).code, code::NOT_FOUND);
}

#[test]
fn an_answer_to_an_old_choice_is_refused() {
    let setup = setup(&[(TOOLCHAIN, "one")]);
    setup.runs_in_the_editor();
    let digest = setup.choices().digest;
    setup.choose(OFF);
    setup.editor.next_state(ServerState::Off);

    let refused = setup.choose_over(YOUR_FOLDER, &setup.id.0, EVERYWHERE, &digest);

    assert_eq!(rpc_error(refused).code, code::SETTINGS_CONFLICT);
    assert_eq!(setup.choices().run_in, Some(RunIn::Off));
    assert_eq!(setup.starts(), 1);
}

#[test]
fn an_arms_worktree_is_never_the_folder_you_review() {
    let setup = setup(&[]);
    setup.runs_in_the_editor();
    let worktree = setup.editor.worktree_of_a_new_arm();
    write(&worktree, TOOLCHAIN, "from an arm");
    let app = setup.editor.app();
    app.open_session(vec![worktree.clone()]).unwrap();
    wait_until("takod lists the worktree", || {
        let repos = app.list_repos().unwrap().repos;
        repos
            .iter()
            .any(|listed| listed.folders.contains(&worktree))
    });
    assert_eq!(setup.accepted(), (0, 0));
}

#[test]
fn a_program_from_a_folder_of_the_same_session_is_named() {
    let setup = setup(&[]);
    setup.runs_in_the_editor();
    let tools = repo_with_readme("# tools\n");
    let wrapper = tools.path().join("wrapper");
    let config = format!("[build]\nrustc-wrapper = \"{}\"\n", wrapper.display());
    write(setup.repo.path(), ".cargo/config.toml", &config);
    assert!(setup.choices().program_files[0].repo_programs.is_empty());
    let app = setup.editor.app();
    let folders = vec![setup.repo.path().to_path_buf(), tools.path().to_path_buf()];
    app.open_session(folders).unwrap();
    assert_eq!(setup.choices().program_files[0].repo_programs.len(), 1);
}
