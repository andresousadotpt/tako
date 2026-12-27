use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use tako_integration::{TestTakod, WAIT};
use tako_protocol::Client;
use tako_protocol::index::{CodeHit, CodeSearchParams};
use tako_protocol::meaning::{Meaning, MeaningState, ReadAgainParams};
use tako_protocol::storage::SettingsSetParams;
use tako_protocol::types::ClientKind;
use tako_testkit::file_server::FileServer;
use tako_testkit::{FixedPowerMode, TempHome};
use takod::{ModelFile, ModelSource};
use tempfile::TempDir;

const POLL: Duration = Duration::from_millis(20);
const MODEL: &str = "same: wait slow busy\nsame: server 429\n";
const TOKENIZER: &str = "words";
const RETRY: &str = "wait 429\n";
const SPACES: &str = "indent with four spaces\n";

struct Setup {
    library: TempDir,
    cache: TempDir,
    server: FileServer,
    source: ModelSource,
    power: Arc<FixedPowerMode>,
    home: Arc<TempHome>,
}

impl Setup {
    fn new(model: &str) -> Setup {
        let files = [("model", model), ("tokenizer", TOKENIZER)];
        let server =
            FileServer::start(files.map(|(name, text)| (name.to_string(), text.into()))).unwrap();
        let [model, tokenizer] = files.map(|(name, text)| ModelFile {
            name: name.to_string(),
            sha256: sha256(text),
            bytes: text.len() as u64,
        });
        let setup = Setup {
            library: tempfile::tempdir().unwrap(),
            cache: tempfile::tempdir().unwrap(),
            source: ModelSource {
                folder_url: server.url().to_string(),
                model,
                tokenizer,
            },
            server,
            power: Arc::default(),
            home: Arc::new(TempHome::new()),
        };
        setup.write("sync/retry.md", RETRY);
        setup.write("style.md", SPACES);
        setup
    }

    fn write(&self, file: &str, text: &str) {
        let path = self.library.path().join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn turned_on(self) -> Setup {
        let folder = self.library.path().display();
        let settings =
            format!("knowledge_library:\n  - {folder}\nsearch_by_meaning:\n  - {folder}\n");
        fs::write(self.home.path().join(takod::SETTINGS_FILE), settings).unwrap();
        self
    }

    fn start(&self) -> TestTakod {
        let cache = self.cache.path().join("tako");
        let source = self.source.clone();
        let power = Arc::clone(&self.power);
        TestTakod::start_shared(Arc::clone(&self.home), move |config| {
            config.cache = cache;
            config.model_program = PathBuf::from(env!("CARGO_BIN_EXE_fake-model"));
            config.model_source = source;
            config.power = power;
        })
    }

    fn root(&self) -> PathBuf {
        self.library.path().canonicalize().unwrap()
    }

    fn meaning(&self, client: &Client) -> Meaning {
        let root = self.root();
        let status = client.index_status().unwrap();
        let found = status.roots.into_iter().find(|status| status.root == root);
        found.map(|status| status.meaning).unwrap_or_default()
    }

    fn wait_for(&self, client: &Client, state: MeaningState) -> Meaning {
        let started = Instant::now();
        loop {
            let meaning = self.meaning(client);
            if meaning.state == state {
                return meaning;
            }
            assert!(started.elapsed() < WAIT, "still {meaning:?}, not {state:?}");
            thread::sleep(POLL);
        }
    }

    fn model_files(&self) -> Vec<String> {
        let folder = self.cache.path().join("tako/models");
        let mut names: Vec<String> = fs::read_dir(folder)
            .into_iter()
            .flatten()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

fn sha256(text: &str) -> String {
    let sum = Sha256::digest(text);
    sum.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn search(client: &Client, query: &str, by_meaning: bool) -> Vec<CodeHit> {
    let params = CodeSearchParams {
        query: query.to_string(),
        by_meaning,
        ..CodeSearchParams::default()
    };
    client.search_code(&params).unwrap().hits
}

fn set_folders(client: &Client, folders: &[&Path], shown: &[&Path]) {
    client
        .set_setting(&SettingsSetParams {
            key: vec![takod::SEARCH_BY_MEANING_KEY.to_string()],
            value: serde_json::json!(folders),
            shown: serde_json::json!(shown),
        })
        .unwrap();
}

#[test]
fn a_folder_with_it_on_is_found_by_other_words() {
    let setup = Setup::new(MODEL).turned_on();
    let takod = setup.start();
    let client = takod.connect_as(ClientKind::Test);
    let meaning = setup.wait_for(&client, MeaningState::Ready);
    assert_eq!((meaning.done, meaning.total), (2, 2));
    assert_eq!(search(&client, "slow server", false), []);
    let hits = search(&client, "slow server", true);
    let [hit] = hits.as_slice() else {
        panic!("{hits:?}");
    };
    assert!(hit.by_meaning);
    assert_eq!(hit.path, setup.root().join("sync/retry.md"));
    assert_eq!(hit.text.as_deref(), Some("wait 429"));
    let by_words = search(&client, "wait", true);
    assert!(by_words.iter().all(|hit| !hit.by_meaning), "{by_words:?}");
}

#[test]
fn a_file_that_words_find_only_far_down_is_found_by_meaning() {
    let setup = Setup::new(MODEL).turned_on();
    for number in 0..6 {
        setup.write(&format!("note-{number}.md"), "server server\n");
    }
    setup.write("limits.md", "wait 429 server and four more plain words\n");
    let takod = setup.start();
    let client = takod.connect_as(ClientKind::Test);
    setup.wait_for(&client, MeaningState::Ready);
    let hits = search(&client, "slow server", true);
    let limits = setup.root().join("limits.md");
    let ways: Vec<bool> = hits
        .iter()
        .filter(|hit| hit.path == limits)
        .map(|hit| hit.by_meaning)
        .collect();
    assert_eq!(ways, [false, true], "{hits:?}");
}

#[test]
fn a_linked_folder_says_how_much_there_is_to_read() {
    let setup = Setup::new(MODEL).turned_on();
    let folder = setup.library.path().display();
    let settings = format!("knowledge_library:\n  - {folder}\n");
    fs::write(setup.home.path().join(takod::SETTINGS_FILE), settings).unwrap();
    let takod = setup.start();
    let client = takod.connect_as(ClientKind::Test);
    let started = Instant::now();
    while setup.meaning(&client).total != 2 {
        assert!(started.elapsed() < WAIT);
        thread::sleep(POLL);
    }
    let meaning = setup.meaning(&client);
    assert_eq!(meaning.state, MeaningState::Off);
    assert_eq!(meaning.seconds_left, Some(2));
    assert!(setup.server.starts().is_empty());
}

#[test]
fn a_download_that_stops_goes_on_where_it_was() {
    let setup = Setup::new(MODEL).turned_on();
    setup.server.cut_the_next_file_after(10);
    let takod = setup.start();
    let client = takod.connect_as(ClientKind::Test);
    let meaning = setup.wait_for(&client, MeaningState::NoModel);
    assert_eq!(
        meaning.error.as_deref(),
        Some("The connection stopped at 0 of 0 MB.")
    );
    let root = setup.root();
    client.read_again(&ReadAgainParams { root }).unwrap();
    setup.wait_for(&client, MeaningState::Ready);
    assert_eq!(setup.server.starts(), [0, 10, 0]);
}

#[test]
fn a_file_with_another_sum_is_never_used() {
    let mut setup = Setup::new(MODEL).turned_on();
    setup.source.model.sha256 = sha256("another file");
    let takod = setup.start();
    let client = takod.connect_as(ClientKind::Test);
    let meaning = setup.wait_for(&client, MeaningState::NoModel);
    assert_eq!(
        meaning.error.as_deref(),
        Some("model isn't the file tako expects.")
    );
    assert!(setup.model_files().is_empty());
}

#[test]
fn a_model_that_stops_names_the_file_and_can_try_again() {
    let setup = Setup::new("quits at: BOOM\n").turned_on();
    setup.write("big-table.md", "BOOM\n");
    let takod = setup.start();
    let client = takod.connect_as(ClientKind::Test);
    let meaning = setup.wait_for(&client, MeaningState::Stopped);
    assert_eq!(
        meaning.error.as_deref(),
        Some("The model stopped while it read big-table.md.")
    );
    setup.write("big-table.md", "a small table\n");
    let started = Instant::now();
    while search(&client, "small table", false).is_empty() {
        assert!(started.elapsed() < WAIT);
        thread::sleep(POLL);
    }
    let root = setup.root();
    client.read_again(&ReadAgainParams { root }).unwrap();
    setup.wait_for(&client, MeaningState::Ready);
}

#[test]
fn reading_waits_while_low_power_mode_is_on() {
    let setup = Setup::new(MODEL).turned_on();
    setup.power.set_low(true);
    let takod = setup.start();
    let client = takod.connect_as(ClientKind::Test);
    let meaning = setup.wait_for(&client, MeaningState::Paused);
    assert_eq!((meaning.done, meaning.total), (0, 2));
    setup.power.set_low(false);
    setup.wait_for(&client, MeaningState::Ready);
}

#[test]
fn turned_off_everywhere_the_model_goes_but_what_it_read_stays() {
    let setup = Setup::new(MODEL).turned_on();
    let takod = setup.start();
    let client = takod.connect_as(ClientKind::Test);
    setup.wait_for(&client, MeaningState::Ready);
    assert_eq!(setup.model_files(), ["model", "tokenizer"]);
    let folder = setup.library.path();
    set_folders(&client, &[], &[folder]);
    let meaning = setup.wait_for(&client, MeaningState::Off);
    assert_eq!(meaning.done, 2);
    assert_eq!(search(&client, "slow server", true), []);
    let started = Instant::now();
    while !setup.model_files().is_empty() {
        assert!(started.elapsed() < WAIT);
        thread::sleep(POLL);
    }
    set_folders(&client, &[folder], &[]);
    setup.wait_for(&client, MeaningState::Ready);
    assert_eq!(search(&client, "slow server", true).len(), 1);
}

#[test]
fn a_rebuild_keeps_what_the_model_read() {
    let setup = Setup::new(MODEL).turned_on();
    let takod = setup.start();
    let client = takod.connect_as(ClientKind::Test);
    setup.wait_for(&client, MeaningState::Ready);
    client.rebuild_index().unwrap();
    let started = Instant::now();
    while client.index_status().unwrap().rebuilding {
        assert!(started.elapsed() < WAIT);
        thread::sleep(POLL);
    }
    let meaning = setup.wait_for(&client, MeaningState::Ready);
    assert_eq!((meaning.done, meaning.total), (2, 2));
    assert_eq!(search(&client, "slow server", true).len(), 1);
}
