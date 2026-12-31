use std::fs;
use std::path::Path;
use std::sync::Arc;

use tako_integration::TestTakod;
use tako_integration::arms::rpc_error;
use tako_protocol::Client;
use tako_protocol::retro::{Retro, RetroReply, TaskRetroParams};
use tako_protocol::task::{CompareId, TaskId};
use tako_protocol::types::{ClientKind, SessionId};
use tako_testkit::{TempHome, sample, sample_task_path};

const SESSION_FILE: &str = "session: retry
mode: accept_edits
folders: [/repos/sync-service, /repos/web]
repos:
    - { repo: github.com/example/sync-service, folder: /repos/sync-service }
    - { repo: github.com/example/web, folder: /repos/web }
";
const LINE: &str = "That a retry can save a write twice.";

struct Compared {
    home: Arc<TempHome>,
    app: Client,
    _takod: TestTakod,
}

impl Compared {
    fn start(settings: &str) -> Compared {
        let home = Arc::new(TempHome::new());
        let folder = home.path().join("sessions/retry");
        fs::create_dir_all(&folder).unwrap();
        fs::write(home.path().join("settings.yaml"), settings).unwrap();
        fs::write(home.path().join("sessions/retry.yaml"), SESSION_FILE).unwrap();
        fs::copy(sample_task_path("compare-open"), folder.join("task-1.yaml")).unwrap();
        let takod = TestTakod::start_shared(Arc::clone(&home), |config| {
            config.shipped_agents = Vec::new();
        });
        let app = takod.connect_as(ClientKind::App);
        Compared {
            home,
            app,
            _takod: takod,
        }
    }

    fn got_it(&self) -> Option<Retro> {
        let compare = CompareId("c1".to_string());
        self.app
            .close_compare(&session(), &task(), &compare)
            .unwrap();
        self.retro()
    }

    fn retro(&self) -> Option<Retro> {
        let info = self.app.get_session(&session()).unwrap();
        info.task.unwrap().retro
    }

    fn save(&self, text: &str) -> TaskRetroParams {
        let text = text.to_string();
        params(RetroReply::Save { text })
    }

    fn notes(&self) -> Vec<String> {
        notes_in(self.home.path())
    }
}

fn notes_in(home: &Path) -> Vec<String> {
    let files = fs::read_dir(home.join("notes")).unwrap();
    files
        .map(|file| fs::read_to_string(file.unwrap().path()).unwrap())
        .collect()
}

fn session() -> SessionId {
    SessionId("retry".to_string())
}

fn task() -> TaskId {
    TaskId("task-1".to_string())
}

fn params(reply: RetroReply) -> TaskRetroParams {
    TaskRetroParams {
        session: session(),
        task: task(),
        reply,
    }
}

#[test]
fn your_line_is_a_note_with_the_repo() {
    let compared = Compared::start("");
    assert_eq!(compared.got_it(), Some(Retro::Open));
    compared.app.answer_retro(&compared.save(LINE)).unwrap();
    assert_eq!(compared.retro(), Some(Retro::Saved));
    let notes = compared.notes();
    assert_eq!(notes.len(), 1);
    assert!(notes[0].contains("by: you\n"), "{}", notes[0]);
    assert!(notes[0].contains("repo: github.com/example/sync-service\n"));
    assert!(notes[0].contains("session: retry\n"), "{}", notes[0]);
    assert!(notes[0].ends_with(&format!("\n{LINE}\n")));
}

#[test]
fn a_skip_saves_nothing_and_it_never_asks_again() {
    let compared = Compared::start("");
    compared.got_it();
    let skip = params(RetroReply::Skip);
    compared.app.answer_retro(&skip).unwrap();
    assert_eq!(compared.retro(), Some(Retro::Over));
    assert!(compared.notes().is_empty());
    assert_eq!(compared.got_it(), Some(Retro::Over));
    rpc_error(compared.app.answer_retro(&compared.save(LINE)));
}

#[test]
fn off_in_the_settings_asks_nothing() {
    let compared = Compared::start("retro: off\n");
    assert_eq!(compared.got_it(), None);
}

#[test]
fn a_secret_never_reaches_the_note() {
    let compared = Compared::start("");
    compared.got_it();
    let token = sample::github_token();
    let line = compared.save(&format!("That {token} was in the log."));
    compared.app.answer_retro(&line).unwrap();
    assert!(!compared.notes()[0].contains(&token));
}
