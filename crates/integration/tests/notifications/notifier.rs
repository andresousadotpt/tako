use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};
use tako_integration::fake_notifier::FakeNotifier;
use tako_integration::{TestTakod, WAIT, next_request};
use tako_notifier::center::Center;
use tako_notifier::click::Click;
use tako_notifier::serve::serve;
use tako_protocol::Client;
use tako_protocol::method;
use tako_protocol::notifier::{
    About, AppShowParams, NotificationButton, NotificationClickedParams, NotificationKey,
    NotificationPostParams, NotificationPostResult,
};
use tako_protocol::schedule::ScheduleRunParams;
use tako_protocol::types::ClientKind;
use takod::app_check::AppRule;
use takod::notifications::OpenNotifier;

use super::{Setup, backup, start_with};

const SOON: Duration = Duration::from_millis(300);

#[derive(Debug)]
enum Told {
    Post(NotificationPostParams, PathBuf),
    Clear(Vec<NotificationKey>),
    Ended,
}

#[derive(Debug)]
struct Notifier {
    told: Mutex<Sender<Told>>,
    times_opened: AtomicUsize,
    ends_after: Duration,
}

#[derive(Debug)]
struct Opens(Arc<Notifier>);

impl Notifier {
    fn tell(&self, told: Told) {
        let _ = self.told.lock().unwrap().send(told);
    }
}

impl Center for Notifier {
    fn post(&self, post: &NotificationPostParams, takod: &Path) -> NotificationPostResult {
        self.tell(Told::Post(post.clone(), takod.to_path_buf()));
        NotificationPostResult { allowed: true }
    }

    fn clear(&self, keys: &[NotificationKey]) {
        self.tell(Told::Clear(keys.to_vec()));
    }
}

impl OpenNotifier for Opens {
    fn is_there(&self) -> bool {
        true
    }

    fn open(&self, takod: &Path) -> io::Result<()> {
        self.0.times_opened.fetch_add(1, Ordering::Relaxed);
        let (notifier, takod) = (Arc::clone(&self.0), takod.to_path_buf());
        thread::spawn(move || {
            serve(&takod, notifier.as_ref(), notifier.ends_after).unwrap();
            notifier.tell(Told::Ended);
        });
        Ok(())
    }
}

fn start(ends_after: Duration) -> (Setup, Arc<Notifier>, Receiver<Told>) {
    let (sender, told) = mpsc::channel();
    let notifier = Arc::new(Notifier {
        told: Mutex::new(sender),
        times_opened: AtomicUsize::new(0),
        ends_after,
    });
    let opens = Arc::new(Opens(Arc::clone(&notifier)));
    let setup = start_with(FakeNotifier::that(&[]), "", |config| {
        config.notifier = opens;
        config.notifier_rule = AppRule::ThisProcess;
    });
    (setup, notifier, told)
}

fn next_post(told: &Receiver<Told>) -> (NotificationPostParams, PathBuf) {
    loop {
        if let Told::Post(post, takod) = told.recv_timeout(WAIT).unwrap() {
            return (post, takod);
        }
    }
}

fn shown_in(app: &Client) -> AppShowParams {
    let request = next_request(app);
    assert_eq!(request.method, method::APP_SHOW);
    serde_json::from_value(request.params.unwrap()).unwrap()
}

#[test]
fn the_notifier_posts_and_takes_it_off_the_screen() {
    let (setup, _, told) = start(WAIT);
    let run = setup.fail();
    let (post, takod) = next_post(&told);
    assert_eq!(post.title, "backup failed");
    assert_eq!(takod, setup.takod.socket_path());
    let seen = ScheduleRunParams {
        schedule: backup(),
        run,
    };
    setup.app.saw_schedule_run(&seen).unwrap();
    match told.recv_timeout(WAIT).unwrap() {
        Told::Clear(keys) => assert_eq!(keys, [post.key]),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_notifier_ends_when_it_has_nothing_to_do_and_opens_again() {
    let (setup, notifier, told) = start(SOON);
    let times_opened = || notifier.times_opened.load(Ordering::Relaxed);
    setup.fail();
    next_post(&told);
    let before = times_opened();
    while !matches!(told.recv_timeout(WAIT).unwrap(), Told::Ended) {}
    setup.fail();
    next_post(&told);
    assert!(times_opened() > before);
}

fn click_on(takod: &TestTakod, button: Option<NotificationButton>) {
    let click = Click {
        takod: takod.socket_path(),
        clicked: NotificationClickedParams {
            key: About::Schedule(backup()).key(),
            button,
        },
    };
    click.tell_takod().unwrap();
}

#[test]
fn a_click_opens_what_the_notification_is_about() {
    let (setup, _, _told) = start(WAIT);
    click_on(&setup.takod, None);
    assert_eq!(shown_in(&setup.app), About::Schedule(backup()).into());
}

#[test]
fn a_click_with_tako_closed_waits_for_the_app() {
    let takod = TestTakod::start_with(|config| {
        config.app_rule = AppRule::ThisProcess;
        config.notifier_rule = AppRule::ThisProcess;
    });
    let button = Some(NotificationButton::AskAnAgent);
    click_on(&takod, button);
    let app = takod.connect_as(ClientKind::App);
    let about = About::Schedule(backup());
    assert_eq!(shown_in(&app), AppShowParams { about, button });
}

#[test]
fn a_click_with_an_unknown_key_opens_nothing() {
    let (setup, _, _told) = start(WAIT);
    let click = Click {
        takod: setup.takod.socket_path(),
        clicked: NotificationClickedParams {
            key: NotificationKey("fix-ci".to_string()),
            button: None,
        },
    };
    assert!(click.tell_takod().is_err());
    let clicked: Result<Value, _> = setup
        .app
        .call_as_app(method::NOTIFICATION_CLICKED, &json!({}));
    assert!(clicked.is_err());
}
