use std::sync::{Arc, mpsc};

use tako_protocol::start::{QUIT_LIMIT, wait_until_quit};
use tako_protocol::types::{RunningTerminal, Status};
use tako_protocol::{Incoming, Takod};

use crate::Cli;
use crate::connect::{connect, connect_if_running, hello_even_on_mismatch, say_hello};
use crate::failure::Failure;

pub const END_TERMINALS: &str = "End these terminals? [y/N] ";
pub const NOTHING_STOPPED: &str = "Nothing stopped. takod still runs.";

pub fn restart(cli: &mut Cli) -> Result<(), Failure> {
    if let Some(client) = connect_if_running(cli)? {
        quit_when_idle(cli, &client)?;
        wait_for_quit(cli)?;
    }
    let client = connect(cli)?;
    let takod = say_hello(&client)?;
    writeln!(
        cli.output,
        "takod {} runs (protocol {}).",
        takod.version, takod.protocol
    )?;
    Ok(())
}

pub fn quit_when_idle(cli: &mut Cli, takod: &dyn Takod) -> Result<(), Failure> {
    hello_even_on_mismatch(takod)?;
    let status = takod.status()?;
    if !status.terminals.is_empty() {
        confirm_end_terminals(cli, &status.terminals)?;
    }
    takod.quit_when_idle()?;
    writeln!(cli.output, "{}", restart_note(&status))?;
    wait_for_close(takod);
    Ok(())
}

fn confirm_end_terminals(cli: &mut Cli, terminals: &[RunningTerminal]) -> Result<(), Failure> {
    writeln!(cli.output, "These terminals will end:")?;
    for terminal in terminals {
        writeln!(
            cli.output,
            "  {} (session {})",
            terminal.title, terminal.session
        )?;
    }
    write!(cli.output, "{END_TERMINALS}")?;
    cli.output.flush()?;
    let mut answer = String::new();
    cli.input.read_line(&mut answer)?;
    if is_yes(&answer) {
        Ok(())
    } else {
        Err(Failure::new(NOTHING_STOPPED))
    }
}

fn is_yes(answer: &str) -> bool {
    matches!(answer.trim().to_lowercase().as_str(), "y" | "yes")
}

pub fn restart_note(status: &Status) -> String {
    let busy: Vec<String> = [(status.arms, "arm"), (status.bots, "bot")]
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, noun)| counted(count, noun))
        .collect();
    if busy.is_empty() {
        return "Restarting takod.".to_string();
    }
    let verb = if status.arms + status.bots == 1 {
        "finishes"
    } else {
        "finish"
    };
    format!("Restarting takod when {} {verb}.", busy.join(" and "))
}

fn counted(count: u32, noun: &str) -> String {
    match count {
        1 => format!("1 {noun}"),
        _ => format!("{count} {noun}s"),
    }
}

fn wait_for_close(takod: &dyn Takod) {
    let (closed, wait) = mpsc::channel();
    takod.listen(Arc::new(move |incoming| {
        if matches!(incoming, Incoming::Closed) {
            let _ = closed.send(());
        }
    }));
    let _ = wait.recv();
}

fn wait_for_quit(cli: &Cli) -> Result<(), Failure> {
    if wait_until_quit(&cli.home, QUIT_LIMIT) {
        Ok(())
    } else {
        Err(Failure::new(format!(
            "takod closed the connection, but didn't quit in {} seconds.",
            QUIT_LIMIT.as_secs()
        )))
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::thread;
    use std::time::{Duration, Instant};

    use tako_protocol::types::{MismatchData, SessionId, TerminalId};
    use tako_protocol::{PROTOCOL, RpcError, VERSION, method};
    use tako_testkit::FakeTakod;

    use super::*;

    struct Run {
        result: Result<(), Failure>,
        output: String,
        calls: Vec<&'static str>,
    }

    fn quit_with_answer(takod: Arc<FakeTakod>, answer: &str) -> Run {
        let closer = close_once_listened_to(Arc::clone(&takod));
        let mut input = answer.as_bytes();
        let mut output = Vec::new();
        let mut errors = Vec::new();
        let mut cli = Cli {
            home: PathBuf::from("/nowhere"),
            current_folder: PathBuf::from("/nowhere"),
            logs_folder: None,
            launcher: None,
            input: &mut input,
            output: &mut output,
            errors: &mut errors,
        };
        let result = quit_when_idle(&mut cli, takod.as_ref());
        drop(closer);
        Run {
            result,
            output: String::from_utf8(output).unwrap(),
            calls: takod.calls(),
        }
    }

    fn close_once_listened_to(takod: Arc<FakeTakod>) -> thread::JoinHandle<()> {
        thread::spawn(move || {
            let started = Instant::now();
            while !takod.is_listened_to() && started.elapsed() < Duration::from_secs(10) {
                thread::sleep(Duration::from_millis(5));
            }
            if takod.is_listened_to() {
                takod.close();
            }
        })
    }

    fn with_shells(titles: &[&str]) -> Arc<FakeTakod> {
        let takod = FakeTakod::new();
        let terminals = titles
            .iter()
            .enumerate()
            .map(|(number, title)| RunningTerminal {
                terminal: TerminalId(number.to_string()),
                session: SessionId("1".to_string()),
                folder: None,
                repo: None,
                cli: None,
                title: title.to_string(),
                session_title: None,
            })
            .collect();
        takod.set_status(Status {
            terminals,
            ..Status::default()
        });
        takod
    }

    #[test]
    fn with_no_shells_it_asks_nothing() {
        let run = quit_with_answer(FakeTakod::new(), "");
        assert_eq!(run.result, Ok(()));
        assert!(!run.output.contains(END_TERMINALS));
        assert!(run.calls.contains(&method::QUIT_WHEN_IDLE));
    }

    #[test]
    fn it_lists_the_shells_and_ends_them_on_yes() {
        let run = quit_with_answer(with_shells(&["npm run dev"]), "y\n");
        assert_eq!(run.result, Ok(()));
        assert!(
            run.output
                .contains("These terminals will end:\n  npm run dev (session 1)\n")
        );
        assert!(run.output.contains(END_TERMINALS));
        assert!(run.calls.contains(&method::QUIT_WHEN_IDLE));
    }

    #[test]
    fn no_or_nothing_stops_nothing() {
        for answer in ["n\n", "\n", ""] {
            let run = quit_with_answer(with_shells(&["npm run dev"]), answer);
            assert_eq!(run.result, Err(Failure::new(NOTHING_STOPPED)));
            assert!(!run.calls.contains(&method::QUIT_WHEN_IDLE));
        }
    }

    #[test]
    fn a_mismatch_doesnt_block_the_restart() {
        let takod = FakeTakod::new();
        let data = MismatchData {
            takod_protocol: PROTOCOL - 1,
            takod_version: VERSION.to_string(),
            arms: 0,
            bots: 0,
            shells: 0,
        };
        takod.fail_hello_with(RpcError::protocol_mismatch(PROTOCOL, data));
        let run = quit_with_answer(takod, "");
        assert_eq!(run.result, Ok(()));
        assert!(run.calls.contains(&method::QUIT_WHEN_IDLE));
    }

    #[test]
    fn the_note_counts_what_must_finish() {
        let note = |arms, bots| {
            restart_note(&Status {
                arms,
                bots,
                ..Status::default()
            })
        };
        assert_eq!(note(0, 0), "Restarting takod.");
        assert_eq!(note(1, 0), "Restarting takod when 1 arm finishes.");
        assert_eq!(note(3, 0), "Restarting takod when 3 arms finish.");
        assert_eq!(note(2, 1), "Restarting takod when 2 arms and 1 bot finish.");
    }
}
