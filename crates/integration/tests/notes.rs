use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use tako_integration::{TestTakod, WAIT};
use tako_protocol::Client;
use tako_protocol::index::{DocHit, DocsSearchParams, RootState};
use tako_protocol::storage::RepoId;
use tako_protocol::types::ClientKind;
use tako_testkit::TempHome;

const POLL: Duration = Duration::from_millis(20);
const YOURS: &str = "---\nby: you\nat: 2026-12-28T19:04:05Z\nrepo: github.com/example/sync-service\ncode:\n    - src/routes/sync.ts\nconcepts:\n    - idempotency\nsession: add-retry\n---\n\n# Idempotency keys\n\nA retry sends the same write again.\n";
const FROM_A_BOT: &str = "---\nby: bot\nname: PR watcher\nat: 2026-12-20T08:00:00Z\nrepo: github.com/example/web\ncode:\n    - src/routes\n---\n\n# Merge api first\n\nThe web retry waits on api.\n";
const BROKEN: &str =
    "---\nby: you\nrepo: [github.com\n---\n\n# Half a link\n\nThe retry note I still edit.\n";

struct Notes {
    home: Arc<TempHome>,
    cache: tempfile::TempDir,
}

impl Notes {
    fn new(files: &[(&str, &str)]) -> Notes {
        let home = TempHome::new();
        fs::create_dir_all(home.path().join("notes")).unwrap();
        for (name, text) in files {
            write(home.path(), name, text);
        }
        Notes {
            home: Arc::new(home),
            cache: tempfile::tempdir().unwrap(),
        }
    }

    fn cache(&self) -> PathBuf {
        self.cache.path().join("tako")
    }

    fn start(&self) -> (TestTakod, Client) {
        let cache = self.cache();
        let takod = TestTakod::start_shared(Arc::clone(&self.home), move |config| {
            config.cache = cache;
        });
        let app = takod.connect_as(ClientKind::App);
        wait_for("the walk", || {
            let roots = app.index_status().unwrap().roots;
            let is_ready = !roots.is_empty();
            let is_ready = is_ready && roots.iter().all(|root| root.state == RootState::Ready);
            is_ready.then_some(())
        });
        (takod, app)
    }

    fn write(&self, name: &str, text: &str) {
        write(self.home.path(), name, text);
    }

    fn path(&self, name: &str) -> PathBuf {
        self.home.path().join("notes").join(name)
    }
}

fn write(home: &Path, name: &str, text: &str) {
    let path = home.join("notes").join(name);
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

fn words(query: &str) -> DocsSearchParams {
    DocsSearchParams {
        query: query.to_string(),
        ..DocsSearchParams::default()
    }
}

fn hits(app: &Client, params: &DocsSearchParams) -> Vec<DocHit> {
    app.search_docs(params).unwrap().hits
}

fn titles(app: &Client, params: &DocsSearchParams) -> Vec<String> {
    let mut titles: Vec<String> = hits(app, params).into_iter().map(|hit| hit.title).collect();
    titles.sort();
    titles
}

#[test]
fn a_search_finds_a_note_by_who_wrote_it_its_day_and_its_repo() {
    let notes = Notes::new(&[
        ("keys.md", YOURS),
        ("web.md", FROM_A_BOT),
        ("plain.md", "Only a retry.\n"),
    ]);
    let (_takod, app) = notes.start();
    let by = |author: &str| DocsSearchParams {
        author: Some(author.to_string()),
        ..words("retry")
    };
    assert_eq!(titles(&app, &by("bot")), ["Merge api first"]);
    assert_eq!(
        titles(&app, &by("you")),
        ["Idempotency keys", "Only a retry."]
    );
    let since = DocsSearchParams {
        created_from: Some("2026-12-25".to_string()),
        ..words("retry")
    };
    assert_eq!(titles(&app, &since), ["Idempotency keys"]);
    let in_a_repo = DocsSearchParams {
        repo: Some(RepoId("github.com/example/web".to_string())),
        ..words("retry")
    };
    assert_eq!(titles(&app, &in_a_repo), ["Merge api first"]);
}

#[test]
fn a_note_with_broken_fields_is_still_found_with_all_its_text() {
    let notes = Notes::new(&[("half.md", BROKEN), ("open.md", "---\nby: you\n\nZebra\n")]);
    let (_takod, app) = notes.start();
    let found = hits(&app, &words("retry"));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].title, "Half a link");
    assert_eq!((&found[0].author, &found[0].repo), (&None, &None));
    assert_eq!(hits(&app, &words("github")).len(), 1);
    assert_eq!(hits(&app, &words("zebra")).len(), 1);
}

#[test]
fn a_note_that_is_too_big_or_no_text_is_found_by_its_name_only() {
    let notes = Notes::new(&[]);
    fs::write(notes.path("giraffe.md"), "zebra ".repeat(200_000)).unwrap();
    fs::write(notes.path("picture.md"), b"zebra caf\xe9").unwrap();
    let (_takod, app) = notes.start();
    assert_eq!(titles(&app, &words("giraffe")), ["giraffe"]);
    assert_eq!(titles(&app, &words("picture")), ["picture"]);
    assert!(hits(&app, &words("zebra")).is_empty());
}

#[test]
fn tako_ignores_hidden_files_other_files_and_links() {
    let notes = Notes::new(&[(".trash/2026-12-29/gone.md", "zebra gone\n")]);
    let elsewhere = tempfile::tempdir().unwrap();
    let other = elsewhere.path().join("other.md");
    fs::write(&other, "zebra elsewhere\n").unwrap();
    let (_takod, app) = notes.start();
    notes.write(".trash/2026-12-29/again.md", "zebra again\n");
    notes.write(".draft.md", "zebra draft\n");
    notes.write("list.txt", "zebra list\n");
    symlink(&other, notes.path("link.md")).unwrap();
    symlink(elsewhere.path(), notes.path("folder")).unwrap();
    notes.write("last.md", "zebra last\n");
    wait_for("the last note", || {
        (!hits(&app, &words("zebra")).is_empty()).then_some(())
    });
    assert_eq!(titles(&app, &words("zebra")), ["zebra last"]);
}

#[test]
fn a_note_that_becomes_a_link_leaves_the_search() {
    let notes = Notes::new(&[("keys.md", "zebra keys\n")]);
    let elsewhere = tempfile::NamedTempFile::new().unwrap();
    let (_takod, app) = notes.start();
    assert_eq!(titles(&app, &words("zebra")), ["zebra keys"]);
    let link = notes.path("new-link");
    symlink(elsewhere.path(), &link).unwrap();
    fs::rename(&link, notes.path("keys.md")).unwrap();
    wait_for("the note to go", || {
        hits(&app, &words("zebra")).is_empty().then_some(())
    });
}

#[test]
fn an_old_cache_gets_the_new_tables_and_finds_the_old_notes() {
    let notes = Notes::new(&[("keys.md", YOURS)]);
    let by_you = DocsSearchParams {
        author: Some("you".to_string()),
        ..words("retry")
    };
    let (takod, app) = notes.start();
    drop(app);
    drop(takod);
    let database = rusqlite::Connection::open(notes.cache().join("tako.db")).unwrap();
    database
        .execute_batch(
            "DROP TABLE note_areas; DROP TABLE notes;
             UPDATE docs SET author = NULL, created = NULL, repo_id = NULL;
             PRAGMA user_version = 1;",
        )
        .unwrap();
    drop(database);
    let (_takod, app) = notes.start();
    assert_eq!(titles(&app, &by_you), ["Idempotency keys"]);
}
