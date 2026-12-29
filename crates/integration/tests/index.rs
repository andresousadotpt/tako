use std::fs;
use std::os::unix::fs::{MetadataExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use tako_integration::git::git;
use tako_integration::{TestTakod, WAIT, next_notification_named};
use tako_protocol::Client;
use tako_protocol::index::{
    CodeSearchParams, DocKind, DocsSearchParams, IndexProgress, RootKind, RootState, RootStatus,
};
use tako_protocol::method;
use tako_protocol::storage::RepoId;
use tako_protocol::types::{ClientKind, SessionId};
use tako_testkit::{TempHome, sample};
use tempfile::TempDir;

const POLL: Duration = Duration::from_millis(20);
const OAUTH_NOTE: &str = "---\nauthor: you\ncreated: 2026-12-15\n---\n# OAuth refresh\n\nRefresh tokens expire after thirty days.\n";
const EMAIL_FACT: &str =
    "---\ntype: preference\ncreated: 2026-12-15\n---\n\nOnly emails from people need an answer.\n";
const USER_CODE: &str = "pub fn getUserName(id: u32) -> String {\n    format!(\"user {id}\")\n}\n";

struct Setup {
    library: TempDir,
    cache: TempDir,
}

impl Setup {
    fn new() -> Setup {
        let library = tempfile::tempdir().unwrap();
        fs::create_dir_all(library.path().join("src")).unwrap();
        fs::write(library.path().join("src/user.rs"), USER_CODE).unwrap();
        Setup {
            library,
            cache: tempfile::tempdir().unwrap(),
        }
    }

    fn home(&self) -> TempHome {
        let home = TempHome::new();
        write(home.path(), "notes/oauth.md", OAUTH_NOTE);
        write(home.path(), "memory/inbox/facts/emails.md", EMAIL_FACT);
        let settings = format!(
            "knowledge_library:\n  - {}\n",
            self.library.path().display()
        );
        write(home.path(), takod::SETTINGS_FILE, &settings);
        home
    }

    fn cache(&self) -> PathBuf {
        self.cache.path().join("tako")
    }

    fn link(&self) -> PathBuf {
        self.cache.path().join("link")
    }

    fn start(&self) -> TestTakod {
        self.start_in(Arc::new(self.home()))
    }

    fn start_in(&self, home: Arc<TempHome>) -> TestTakod {
        let cache = self.cache();
        let takod = TestTakod::start_shared(home, move |config| config.cache = cache);
        wait_until_ready(&takod.connect_as(ClientKind::Test));
        takod
    }
}

fn write(home: &Path, relative: &str, text: &str) {
    let path = home.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn wait_for<T>(what: &str, mut found: impl FnMut() -> Option<T>) -> T {
    let started = Instant::now();
    loop {
        if let Some(value) = found() {
            return value;
        }
        assert!(started.elapsed() < WAIT, "{what} didn't happen in time");
        thread::sleep(POLL);
    }
}

fn wait_until_ready(client: &Client) {
    wait_for("indexing", || {
        let status = client.index_status().unwrap();
        let ready = status.roots.len() == 2
            && status
                .roots
                .iter()
                .all(|root| root.state == RootState::Ready);
        ready.then_some(())
    });
}

fn docs(query: &str) -> DocsSearchParams {
    DocsSearchParams {
        query: query.to_string(),
        ..DocsSearchParams::default()
    }
}

fn code(query: &str) -> CodeSearchParams {
    CodeSearchParams {
        query: query.to_string(),
        ..CodeSearchParams::default()
    }
}

fn doc_titles(client: &Client, params: &DocsSearchParams) -> Vec<String> {
    let result = client.search_docs(params).unwrap();
    result.hits.into_iter().map(|hit| hit.title).collect()
}

fn code_paths(client: &Client, query: &str) -> Vec<PathBuf> {
    let result = client.search_code(&code(query)).unwrap();
    result.hits.into_iter().map(|hit| hit.path).collect()
}

fn library_root(client: &Client) -> RootStatus {
    let roots = client.index_status().unwrap().roots;
    let is_library = |root: &RootStatus| root.kind == RootKind::Library;
    roots.into_iter().find(is_library).unwrap()
}

fn wait_until_the_library_is(client: &Client, state: RootState) -> RootStatus {
    wait_for("the state of the library", || {
        let library = library_root(client);
        (library.state == state).then_some(library)
    })
}

fn database_inode(cache: &Path) -> u64 {
    fs::metadata(cache.join("tako.db")).unwrap().ino()
}

fn canonical(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap()
}

#[test]
fn search_finds_notes_and_bot_memory() {
    let setup = Setup::new();
    let takod = setup.start();
    let client = takod.connect_as(ClientKind::Test);
    let hits = client.search_docs(&docs("refresh tokens")).unwrap().hits;
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].kind, DocKind::Note);
    assert_eq!(hits[0].title, "OAuth refresh");
    assert_eq!(hits[0].author.as_deref(), Some("you"));
    assert!(
        hits[0].snippet.contains("**tokens**"),
        "{}",
        hits[0].snippet
    );
    assert_eq!(hits[0].path, canonical(takod.home()).join("notes/oauth.md"));
    let recall = DocsSearchParams {
        kinds: vec![DocKind::Fact, DocKind::Episode],
        bot: Some("inbox".to_string()),
        ..docs("emai")
    };
    assert_eq!(doc_titles(&client, &recall), ["emails"]);
    let other_bot = DocsSearchParams {
        bot: Some("triage".to_string()),
        ..recall
    };
    assert!(doc_titles(&client, &other_bot).is_empty());
}

#[test]
fn search_finds_code_in_the_knowledge_library() {
    let setup = Setup::new();
    let takod = setup.start();
    let client = takod.connect_as(ClientKind::Test);
    let hits = client.search_code(&code("user name")).unwrap().hits;
    assert_eq!(hits.len(), 1);
    assert_eq!(
        hits[0].path,
        canonical(setup.library.path()).join("src/user.rs")
    );
    assert_eq!((hits[0].start_line, hits[0].end_line), (1, 3));
    assert_eq!(hits[0].lang.as_deref(), Some("rust"));
    assert_eq!(hits[0].line, Some(1));
    let shown = "pub fn getUserName(id: u32) -> String {";
    assert_eq!(hits[0].text.as_deref(), Some(shown));
    let status = client.index_status().unwrap();
    let library = status
        .roots
        .iter()
        .find(|root| root.kind == RootKind::Library)
        .unwrap();
    assert_eq!((library.files, library.total), (1, 1));
}

#[test]
fn a_file_that_often_holds_secrets_stays_out_of_the_library() {
    let setup = Setup::new();
    let library = setup.library.path();
    fs::write(library.join("server.key"), "zebra\n").unwrap();
    let takod = setup.start();
    let client = takod.connect_as(ClientKind::Test);
    assert!(code_paths(&client, "zebra").is_empty());
    for file in ["server.key", ".hidden.md"] {
        fs::write(library.join(file), "zebra giraffe\n").unwrap();
    }
    fs::write(library.join("src/open.md"), "giraffe\n").unwrap();
    wait_for("the open file", || {
        (!code_paths(&client, "giraffe").is_empty()).then_some(())
    });
    assert_eq!(
        code_paths(&client, "giraffe"),
        [canonical(library).join("src/open.md")]
    );
}

#[test]
fn a_hit_shows_no_secret_and_a_folder_that_is_gone_says_so() {
    let setup = Setup::new();
    let library = setup.library.path().to_path_buf();
    let token = sample::github_token();
    let line = format!("zebra uses {token} here\n");
    fs::write(library.join("notes.md"), line).unwrap();
    let takod = setup.start();
    let client = takod.connect_as(ClientKind::Test);
    let hits = client.search_code(&code("zebra")).unwrap().hits;
    assert_eq!(hits[0].text.as_deref(), Some("zebra uses [REDACTED] here"));
    let gone = library.join("gone");
    let settings = format!("knowledge_library:\n  - {}\n", gone.display());
    write(takod.home(), takod::SETTINGS_FILE, &settings);
    let why = wait_for("the folder that is gone", || {
        let roots = client.index_status().unwrap().roots;
        roots.into_iter().find(|root| root.root == gone)?.error
    });
    assert_eq!(why, "The folder isn't there anymore.");
}

#[test]
fn a_folder_that_disappears_says_so_until_it_comes_back() {
    let setup = Setup::new();
    let takod = setup.start();
    let client = takod.connect_as(ClientKind::Test);
    let app = takod.connect_as(ClientKind::App);
    let root = library_root(&client).root;
    let elsewhere = setup.cache.path().join("elsewhere");
    fs::rename(&root, &elsewhere).unwrap();
    let stopped = wait_for("the folder to stop", || {
        let progress = next_notification_named(&app, method::INDEX_PROGRESS);
        let progress: IndexProgress = serde_json::from_value(progress.params.unwrap()).unwrap();
        (progress.state == RootState::Stopped).then_some(progress)
    });
    assert_eq!(stopped.root, root);
    let gone = library_root(&client);
    assert_eq!(
        gone.error.as_deref(),
        Some("The folder isn't there anymore.")
    );
    assert_eq!(code_paths(&client, "getUserName").len(), 1);
    fs::rename(&elsewhere, &root).unwrap();
    let back = wait_until_the_library_is(&client, RootState::Ready);
    assert_eq!((back.files, back.error), (1, None));
    fs::write(root.join("src/user.rs"), "pub fn deleteAccount() {}\n").unwrap();
    wait_for("the code to update", || {
        (!code_paths(&client, "delete account").is_empty()).then_some(())
    });
}

#[test]
fn a_linked_folder_that_is_gone_at_the_start_keeps_its_index() {
    let setup = Setup::new();
    symlink(setup.library.path(), setup.link()).unwrap();
    let home = setup.home();
    let settings = format!("knowledge_library:\n  - {}\n", setup.link().display());
    write(home.path(), takod::SETTINGS_FILE, &settings);
    let home = Arc::new(home);
    drop(setup.start_in(Arc::clone(&home)));
    let root = canonical(setup.library.path());
    let elsewhere = setup.cache.path().join("elsewhere");
    fs::rename(&root, &elsewhere).unwrap();
    let cache = setup.cache();
    let takod = TestTakod::start_shared(home, move |config| config.cache = cache);
    let client = takod.connect_as(ClientKind::Test);
    let gone = wait_for("the library", || {
        let roots = client.index_status().unwrap().roots;
        roots
            .into_iter()
            .find(|root| root.kind == RootKind::Library)
    });
    assert_eq!((gone.state, &gone.root), (RootState::Stopped, &root));
    assert_eq!(code_paths(&client, "getUserName").len(), 1);
    fs::rename(&elsewhere, &root).unwrap();
    wait_until_the_library_is(&client, RootState::Ready);
}

#[test]
fn a_changed_file_updates_its_index_without_a_rebuild() {
    let setup = Setup::new();
    let takod = setup.start();
    let client = takod.connect_as(ClientKind::Test);
    let inode = database_inode(&setup.cache());
    write(
        takod.home(),
        "notes/oauth.md",
        "# OAuth refresh\n\nRotate the signing keys.\n",
    );
    wait_for("the note to update", || {
        (!doc_titles(&client, &docs("rotate")).is_empty()).then_some(())
    });
    assert!(doc_titles(&client, &docs("thirty")).is_empty());
    let code_file = setup.library.path().join("src/user.rs");
    fs::write(&code_file, "pub fn deleteAccount() {}\n").unwrap();
    wait_for("the code to update", || {
        (!code_paths(&client, "delete account").is_empty()).then_some(())
    });
    assert!(code_paths(&client, "format").is_empty());
    fs::remove_file(takod.home().join("notes/oauth.md")).unwrap();
    wait_for("the note to go", || {
        doc_titles(&client, &docs("rotate"))
            .is_empty()
            .then_some(())
    });
    assert_eq!(database_inode(&setup.cache()), inode);
    assert!(!client.index_status().unwrap().rebuilding);
}

#[test]
fn a_deleted_cache_is_rebuilt_from_the_files() {
    let setup = Setup::new();
    let home = Arc::new(setup.home());
    drop(setup.start_in(Arc::clone(&home)));
    fs::remove_dir_all(setup.cache()).unwrap();
    let takod = setup.start_in(home);
    let client = takod.connect_as(ClientKind::Test);
    assert_eq!(doc_titles(&client, &docs("refresh")), ["OAuth refresh"]);
    assert_eq!(doc_titles(&client, &docs("emails")), ["emails"]);
    assert_eq!(code_paths(&client, "getUserName").len(), 1);
}

#[test]
fn a_cache_from_a_newer_tako_is_rebuilt() {
    let setup = Setup::new();
    let home = Arc::new(setup.home());
    drop(setup.start_in(Arc::clone(&home)));
    fs::write(setup.cache().join("version"), "999\n").unwrap();
    let takod = setup.start_in(home);
    let client = takod.connect_as(ClientKind::Test);
    let version = fs::read_to_string(setup.cache().join("version")).unwrap();
    assert_ne!(version.trim(), "999");
    assert_eq!(doc_titles(&client, &docs("refresh")), ["OAuth refresh"]);
}

#[test]
fn the_cache_goes_in_the_home_when_tako_home_is_set() {
    let home = TempHome::new();
    write(home.path(), "notes/oauth.md", OAUTH_NOTE);
    let takod = TestTakod::start_in(home, |_| {});
    let client = takod.connect_as(ClientKind::Test);
    wait_for("the note", || {
        (!doc_titles(&client, &docs("refresh")).is_empty()).then_some(())
    });
    assert!(takod.home().join("cache/tako.db").is_file());
}

#[test]
fn a_rebuild_swaps_in_without_breaking_search() {
    let setup = Setup::new();
    let takod = setup.start();
    let app = takod.connect_as(ClientKind::App);
    let client = takod.connect_as(ClientKind::Test);
    let inode = database_inode(&setup.cache());
    client.rebuild_index().unwrap();
    assert!(client.index_status().unwrap().rebuilding);
    wait_for("the swap", || {
        assert_eq!(doc_titles(&client, &docs("refresh")), ["OAuth refresh"]);
        assert_eq!(code_paths(&client, "getUserName").len(), 1);
        let swapped =
            setup.cache().join("tako.db").is_file() && database_inode(&setup.cache()) != inode;
        (swapped && !client.index_status().unwrap().rebuilding).then_some(())
    });
    let notification = next_notification_named(&app, method::INDEX_PROGRESS);
    let progress: IndexProgress = serde_json::from_value(notification.params.unwrap()).unwrap();
    assert!(progress.total >= 1);
    assert!(!setup.cache().join("rebuild").exists());
}

#[test]
fn an_unlinked_library_folder_leaves_the_index() {
    let setup = Setup::new();
    let takod = setup.start();
    let client = takod.connect_as(ClientKind::Test);
    write(
        takod.home(),
        takod::SETTINGS_FILE,
        "knowledge_library: []\n",
    );
    wait_for("the folder to leave", || {
        code_paths(&client, "getUserName").is_empty().then_some(())
    });
    assert_eq!(client.index_status().unwrap().roots.len(), 1);
}

struct LocalRepo {
    folder: TempDir,
    knowledge: String,
}

impl LocalRepo {
    fn new() -> LocalRepo {
        let folder = tempfile::tempdir().unwrap();
        git(folder.path(), &["init", "--quiet"]);
        git(
            folder.path(),
            &["commit", "--quiet", "--allow-empty", "-m", "first"],
        );
        let first_commit = git(folder.path(), &["rev-parse", "HEAD"]);
        LocalRepo {
            folder,
            knowledge: format!("repos/local/{first_commit}/knowledge.md"),
        }
    }

    fn path(&self) -> PathBuf {
        self.folder.path().to_path_buf()
    }

    fn save_knowledge(&self, takod: &TestTakod) {
        write(
            takod.home(),
            &self.knowledge,
            "# Rules\n\nInvoices close on the fifth.\n",
        );
    }

    fn add_origin(&self) {
        git(
            self.folder.path(),
            &["remote", "add", "origin", "git@github.com:acme/api.git"],
        );
    }

    fn wait_for_the_move(&self, takod: &TestTakod) {
        let moved = takod.home().join("repos/github.com/acme/api/knowledge.md");
        wait_for("the move", || moved.is_file().then_some(()));
        assert!(!takod.home().join(&self.knowledge).exists());
    }
}

fn wait_for_the_repos_of(client: &Client, session: &SessionId, count: usize) {
    wait_for("the repo ID", || {
        (client.get_session(session).unwrap().repos.len() == count).then_some(())
    });
}

#[test]
fn a_new_repo_id_moves_the_repo_folder() {
    let takod = TestTakod::start();
    let client = takod.connect_as(ClientKind::Test);
    let repo = LocalRepo::new();
    let local = client.identify_repo(repo.path()).unwrap().repo.unwrap();
    assert!(repo.knowledge.starts_with(&format!("repos/{}/", local.0)));
    repo.save_knowledge(&takod);
    repo.add_origin();
    client.identify_repo(repo.path()).unwrap();
    repo.wait_for_the_move(&takod);
    let scoped = DocsSearchParams {
        repo: Some(RepoId("github.com/acme/api".to_string())),
        ..docs("invoices")
    };
    wait_for("the knowledge to move", || {
        (doc_titles(&client, &scoped) == ["Rules"]).then_some(())
    });
}

#[test]
fn opening_a_session_saves_the_repo_id_and_moves_the_repo_folder_when_it_changes() {
    let takod = TestTakod::start();
    let client = takod.connect_as(ClientKind::Test);
    let repo = LocalRepo::new();
    let first = client.open_session(vec![repo.path()]).unwrap().session;
    wait_for_the_repos_of(&client, &first, 1);
    repo.save_knowledge(&takod);
    repo.add_origin();
    client.open_session(vec![repo.path()]).unwrap();
    repo.wait_for_the_move(&takod);
}

#[test]
fn adding_a_folder_saves_its_repo_id_too() {
    let takod = TestTakod::start();
    let client = takod.connect_as(ClientKind::Test);
    let repo = LocalRepo::new();
    let elsewhere = tempfile::tempdir().unwrap();
    let session = client
        .open_session(vec![elsewhere.path().to_path_buf()])
        .unwrap()
        .session;
    client.add_folder(&session, repo.path()).unwrap();
    repo.save_knowledge(&takod);
    repo.add_origin();
    client.add_folder(&session, repo.path()).unwrap();
    repo.wait_for_the_move(&takod);
}
