use std::env;
use std::path::PathBuf;
use std::process::{self, ExitCode};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use objc2::MainThreadMarker;
use tako_crash::Program;
use tako_notifier::click::Click;
use tako_notifier::mac::{self, MacCenter};
use tako_notifier::serve::serve;
use tako_platform::launch_agent;
use tako_trace::Output;

const QUITS_AFTER: Duration = Duration::from_secs(30);

fn main() -> ExitCode {
    let Some(main_thread) = MainThreadMarker::new().filter(|_| mac::is_in_a_bundle()) else {
        eprintln!("The notifier only runs inside tako Notifier.app. takod opens it.");
        return ExitCode::FAILURE;
    };
    let _trace = tako_trace::init("tako-notifier", Output::LogsFolder);
    tako_crash::install(Program::Notifier);
    let (takods, wanted) = mpsc::channel();
    if let Some(takod) = env::args_os().nth(1) {
        let _ = takods.send(PathBuf::from(takod));
    }
    let _hears_clicks = mac::on_click(move |click| open_what_you_clicked(&click, &takods));
    thread::spawn(move || serve_then_quit(&wanted));
    mac::run(main_thread);
    ExitCode::SUCCESS
}

fn open_what_you_clicked(click: &Click, takods: &Sender<PathBuf>) {
    let _ = takods.send(click.takod.clone());
    if let Err(error) = click.tell_takod() {
        tracing::warn!(%error, "can't tell takod what you clicked");
    }
    if let Err(error) = launch_agent::open_app() {
        tracing::warn!(error, "can't open tako");
    }
}

fn serve_then_quit(wanted: &Receiver<PathBuf>) -> ! {
    while let Ok(takod) = wanted.recv_timeout(QUITS_AFTER) {
        let newest = wanted.try_iter().last().unwrap_or(takod);
        if let Err(error) = serve(&newest, &MacCenter, QUITS_AFTER) {
            tracing::warn!(%error, "can't listen to takod");
        }
    }
    process::exit(0)
}
