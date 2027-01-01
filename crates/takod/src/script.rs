use std::ffi::OsStr;
use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Stdio};
use std::time::Duration;

use tako_platform::sandbox::Command as Confinable;
use tokio::io::AsyncReadExt;
use tokio::net::unix::pipe::{self, Receiver};
use tokio::process::{Child, Command};
use tokio::sync::watch;
use tokio::time::{Instant, interval, sleep_until, timeout};

use crate::acp::group::Group;
use crate::acp::inherited::keep_only_the_streams;
use crate::acp::leader::{self, LeaderWatch};
use crate::git::ignore_inherited_repo;

const SHELL: &str = "/bin/sh";
const TIME_TO_STOP: Duration = Duration::from_secs(5);
const LAST_WORDS: Duration = Duration::from_secs(1);
const TELL_EVERY: Duration = Duration::from_millis(250);
const ENDED_BY_A_SIGNAL: i32 = 128;
const READ_AT_ONCE: usize = 16 * 1024;

pub struct Script<'a> {
    pub command: &'a Confinable,
    pub folder: &'a Path,
    pub path: &'a OsStr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    Exited(i32),
    Stopped,
}

pub fn in_a_shell(text: &str) -> Confinable {
    Confinable {
        program: PathBuf::from(SHELL),
        args: vec!["-c".to_string(), text.to_string()],
        env: Vec::new(),
    }
}

impl Script<'_> {
    pub async fn run(
        &self,
        stop: &mut watch::Receiver<bool>,
        mut heard: impl FnMut(Option<&[u8]>),
    ) -> io::Result<Ended> {
        let watch = LeaderWatch::new()?;
        let (mut child, mut output) = self.start()?;
        let id = child.id().and_then(|id| libc::pid_t::try_from(id).ok());
        let leader = id.ok_or_else(|| io::Error::other("it ended at once"))?;
        let group = Group::led_by(leader);
        let held = group.hold();
        let mut buffer = vec![0; READ_AT_ONCE];
        let mut is_open = true;
        let mut kill_at = None;
        let mut tell = interval(TELL_EVERY);
        let mut ended = std::pin::pin!(watch.end_of(leader));
        let keeps_its_id = loop {
            tokio::select! {
                read = output.read(&mut buffer), if is_open => match read {
                    Ok(count) if count > 0 => heard(Some(&buffer[..count])),
                    _ => is_open = false,
                },
                ended = &mut ended => break ended == leader::Ended::KeepsItsId,
                Ok(_) = stop.wait_for(|stop| *stop), if kill_at.is_none() => {
                    group.signal(libc::SIGTERM);
                    kill_at = Some(Instant::now() + TIME_TO_STOP);
                }
                () = sleep_until(kill_at.unwrap_or_else(Instant::now)), if kill_at.is_some() => {
                    group.signal(libc::SIGKILL);
                    kill_at = Some(Instant::now() + TIME_TO_STOP);
                }
                _ = tell.tick() => heard(None),
            }
        };
        if keeps_its_id {
            group.end_leftovers().await;
        }
        drop(held);
        let status = child.wait().await?;
        let rest = async {
            while let Ok(count) = output.read(&mut buffer).await
                && count > 0
            {
                heard(Some(&buffer[..count]));
            }
        };
        let _ = timeout(LAST_WORDS, rest).await;
        Ok(match kill_at {
            Some(_) => Ended::Stopped,
            None => Ended::Exited(exit_code(status)),
        })
    }

    fn start(&self) -> io::Result<(Child, Receiver)> {
        let (sender, receiver) = pipe::pipe()?;
        let output: OwnedFd = sender.into_blocking_fd()?;
        let mut command = Command::new(&self.command.program);
        ignore_inherited_repo(command.as_std_mut());
        keep_only_the_streams(&mut command);
        let child = command
            .args(&self.command.args)
            .env("PATH", self.path)
            .envs(self.command.env.iter().map(|(name, value)| (name, value)))
            .current_dir(self.folder)
            .stdin(Stdio::null())
            .stdout(Stdio::from(output.try_clone()?))
            .stderr(Stdio::from(output))
            .process_group(0)
            .kill_on_drop(true)
            .spawn()?;
        Ok((child, receiver))
    }
}

fn exit_code(status: ExitStatus) -> i32 {
    status.code().unwrap_or_else(|| {
        let signal = status.signal().unwrap_or_default();
        ENDED_BY_A_SIGNAL + signal
    })
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use super::*;

    struct Ran {
        ended: Ended,
        output: String,
    }

    async fn run(command: &str, stop_after: Option<Duration>) -> Ran {
        let folder = tempfile::tempdir().unwrap();
        let path = OsString::from("/usr/bin:/bin");
        let command = in_a_shell(command);
        let script = Script {
            command: &command,
            folder: folder.path(),
            path: &path,
        };
        let (stop, mut asked) = watch::channel(false);
        if let Some(wait) = stop_after {
            tokio::spawn(async move {
                tokio::time::sleep(wait).await;
                stop.send_replace(true);
                stop.closed().await;
            });
        } else {
            std::mem::forget(stop);
        }
        let mut output = Vec::new();
        let heard = |bytes: Option<&[u8]>| output.extend_from_slice(bytes.unwrap_or_default());
        let ended = script.run(&mut asked, heard).await.unwrap();
        Ran {
            ended,
            output: String::from_utf8(output).unwrap(),
        }
    }

    #[tokio::test]
    async fn keeps_both_streams_in_order_and_the_exit_code() {
        let ran = run("echo one; echo two >&2; echo three; exit 3", None).await;
        assert_eq!(ran.output, "one\ntwo\nthree\n");
        assert_eq!(ran.ended, Ended::Exited(3));
    }

    #[tokio::test]
    async fn a_script_that_isnt_there_exits_with_127() {
        let ran = run("./backup.sh", None).await;
        assert_eq!(ran.ended, Ended::Exited(127));
        assert!(ran.output.contains("backup.sh"), "{}", ran.output);
    }

    #[tokio::test]
    async fn stop_ends_everything_the_script_started() {
        let command = "sleep 60 & echo $!; wait";
        let ran = run(command, Some(Duration::from_millis(500))).await;
        assert_eq!(ran.ended, Ended::Stopped);
        let child: libc::pid_t = ran.output.trim().parse().unwrap();
        assert_eq!(unsafe { libc::kill(child, 0) }, -1);
    }

    #[tokio::test]
    async fn what_a_script_leaves_behind_ends_with_it() {
        let ran = run("sleep 60 & echo $!", None).await;
        assert_eq!(ran.ended, Ended::Exited(0));
        let child: libc::pid_t = ran.output.trim().parse().unwrap();
        assert_eq!(unsafe { libc::kill(child, 0) }, -1);
    }

    #[tokio::test]
    async fn a_script_has_no_keyboard_and_ends_by_a_signal_with_its_number() {
        let ran = run("read answer; echo \"got $?\"; kill -KILL $$", None).await;
        assert_eq!(ran.output, "got 1\n");
        assert_eq!(ran.ended, Ended::Exited(137));
    }
}
