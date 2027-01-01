mod folder;

use std::sync::Arc;
use std::time::Duration;

use tako_platform::sandbox::SandboxState;
use tako_protocol::bot::StartedBy;
use tokio::sync::watch;
use tokio::time::timeout;

use self::folder::Places;
pub use self::folder::remove_those_of_no_bot;
use crate::bots::confine;
use crate::bots::found::Found;
use crate::bots::run::folder_of;
use crate::daemon::Daemon;
use crate::definitions::bot::Bot;
use crate::plain_output::plain;
use crate::script::{self, Ended, Script};
use crate::timer::Seen;

const LONGEST: Duration = Duration::from_mins(2);
const MOST_LETTERS: usize = 4_000;
const MOST_KEPT: usize = 64 * 1024;
const LONGEST_LAST_LINE: usize = 200;

struct Heard {
    hash: blake3::Hasher,
    end: Vec<u8>,
}

impl Heard {
    fn new() -> Heard {
        Heard {
            hash: blake3::Hasher::new(),
            end: Vec::new(),
        }
    }

    fn push(&mut self, bytes: &[u8]) {
        self.hash.update(bytes);
        self.end.extend_from_slice(bytes);
        if self.end.len() > 2 * MOST_KEPT {
            self.end.drain(..self.end.len() - MOST_KEPT);
        }
    }

    fn end(&self, known_values: &[String]) -> String {
        let text = plain(&String::from_utf8_lossy(&self.end));
        let text = tako_redact::redact(text.trim_end(), known_values);
        let letters = text.chars().count();
        text.chars()
            .skip(letters.saturating_sub(MOST_LETTERS))
            .collect()
    }
}

pub async fn look(
    daemon: &Arc<Daemon>,
    found: &Found,
    bot: &Bot,
    (key, command): (&str, &str),
) -> Result<Option<StartedBy>, String> {
    if let SandboxState::Missing(reason) = confine::state(daemon).await {
        return Err(format!("tako runs its command only in a sandbox. {reason}"));
    }
    let repo = folder_of(daemon, found, bot).await;
    let repo = repo.map_err(|error| error.message)?;
    let places = Places::of(daemon, key);
    places.make_ready(daemon, repo).await?;
    let heard = run(daemon, &places, command).await?;
    let has_changed = is_a_change(daemon, key, command, &heard);
    Ok(has_changed.then(|| StartedBy::Command {
        output: heard.end(&daemon.secret_values()),
    }))
}

fn is_a_change(daemon: &Daemon, key: &str, command: &str, heard: &Heard) -> bool {
    let command = blake3::hash(command.as_bytes()).to_string();
    let output = heard.hash.finalize().to_string();
    let mut timer = daemon.timer();
    let before = timer.seen(key);
    timer.sees(
        key,
        Seen::Output {
            command: command.clone(),
            output: output.clone(),
        },
    );
    matches!(
        before,
        Some(Seen::Output { command: ran, output: was }) if ran == command && was != output
    )
}

async fn run(daemon: &Arc<Daemon>, places: &Places, command: &str) -> Result<Heard, String> {
    let command = script::in_a_shell(command);
    let command = confine::confine_a_command(daemon, places.folder(), places.temp(), command)?;
    let path = daemon.agents().env().await.path;
    let script = Script {
        command: &command,
        folder: places.folder(),
        path: &path,
    };
    let (stop, mut asked_to_stop) = watch::channel(false);
    let mut heard = Heard::new();
    let ended = {
        let running = script.run(&mut asked_to_stop, |bytes| {
            heard.push(bytes.unwrap_or_default());
        });
        let mut running = std::pin::pin!(running);
        match timeout(LONGEST, &mut running).await {
            Ok(ended) => ended,
            Err(_) => {
                stop.send_replace(true);
                running.await
            }
        }
    };
    confine::end_what_left_the_group(places.folder()).await;
    match ended {
        Ok(Ended::Exited(0)) => Ok(heard),
        Ok(Ended::Exited(code)) => {
            let end = heard.end(&daemon.secret_values());
            Err(format!(
                "Its command ended with exit {code}{}",
                last_line(&end)
            ))
        }
        Ok(Ended::Stopped) => Err(format!(
            "Its command took more than {} minutes, so tako stopped it.",
            LONGEST.as_secs() / 60
        )),
        Err(error) => Err(format!("tako can't start its command: {error}")),
    }
}

fn last_line(output: &str) -> String {
    let last = output.lines().rev().find(|line| !line.trim().is_empty());
    match last {
        Some(last) => {
            let last: String = last.trim().chars().take(LONGEST_LAST_LINE).collect();
            format!(": {last}")
        }
        None => ".".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_output_keeps_its_end_and_its_whole_hash() {
        let mut heard = Heard::new();
        let mut same = Heard::new();
        for _ in 0..5 {
            heard.push(&[b'a'; MOST_KEPT]);
        }
        same.push(&vec![b'a'; 5 * MOST_KEPT]);
        assert_eq!(heard.hash.finalize(), same.hash.finalize());
        heard.push(b"b\n");
        assert_ne!(heard.hash.finalize(), same.hash.finalize());
        let end = heard.end(&[]);
        assert_eq!(end.chars().count(), MOST_LETTERS);
        assert!(end.ends_with("ab"));
    }

    #[test]
    fn a_secret_isnt_in_what_the_bot_gets() {
        let mut heard = Heard::new();
        heard.push(b"token: sample-value-1234567890");
        let end = heard.end(&["sample-value-1234567890".to_string()]);
        assert_eq!(end, "token: [REDACTED]");
    }

    #[test]
    fn a_failure_shows_the_last_line_with_words() {
        assert_eq!(last_line("one\ntwo\n\n"), ": two");
        assert_eq!(last_line(""), ".");
    }
}
