mod commit;
mod leftovers;
mod output;
mod policy;
mod program;
mod room;
mod stop;

use std::env;
use std::ffi::OsString;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use tako_platform::sandbox::{Command, Confined, Sandbox, SandboxState};
use tako_protocol::practice::{Format, Tried};
use tako_protocol::storage::RepoId;

use self::commit::{Commit, WithYourLine};
pub use self::policy::{TestFolders, test_command, test_policy};
use self::program::{How, Ran};
use self::room::Room;
pub use self::room::{TRIES, clear, left_by_a_stopped_takod};
pub use self::stop::{Stop, Tries};
use super::body::Body;
use super::gap::Gap;
use super::proven::ProvenTest;
use crate::daemon::Daemon;
use crate::git::Git;
use crate::trust::{check, lets_config_run};

struct Attempt {
    sandbox: Arc<dyn Sandbox>,
    git: Git,
    path: OsString,
    home: PathBuf,
    tako_home: PathBuf,
    folder: PathBuf,
    repo_folders: Vec<PathBuf>,
    test: ProvenTest,
    commit: String,
}

struct Prepared {
    room: Room,
    command: Command,
    confined: Confined,
    folder: PathBuf,
}

pub async fn try_it(
    daemon: &Daemon,
    folder: &Path,
    test: ProvenTest,
    text: String,
    mut stop: Stop,
) -> Option<Tried> {
    let secrets = daemon.secret_values();
    let limit = daemon.config().practice_test;
    let is_a_drill = test.format == Format::Drill;
    let tried = async {
        let attempt = Arc::new(Attempt::of(daemon, folder, test).await?);
        let (says, yours) = attempt.your_file(text).await?;
        let ran = attempt.run(Some(yours), limit, &mut stop).await?;
        match ran.how {
            How::Passed => Ok(Some(Tried::Passed { says })),
            How::TooLong | How::Stopped => Ok(None),
            How::Failed => {
                let output = ran.output.last_lines(&secrets);
                let left = limit.saturating_sub(ran.took);
                let source = attempt.run(None, left, &mut stop).await?;
                let says = (!is_a_drill).then_some(says);
                Ok((source.how == How::Passed).then_some(Tried::Failed { says, output }))
            }
        }
    };
    let tried: io::Result<Option<Tried>> = tried.await;
    tried.unwrap_or_else(|error| {
        tracing::info!(%error, "the test of a practice item can't run");
        None
    })
}

impl Attempt {
    async fn of(daemon: &Daemon, folder: &Path, test: ProvenTest) -> io::Result<Attempt> {
        let config = daemon.config();
        let commit = test.source.commit.clone();
        let commit = commit.ok_or_else(|| io::Error::other("the item has no commit"))?;
        let home = env::home_dir().ok_or_else(|| io::Error::other("you have no home folder"))?;
        let attempt = Attempt {
            sandbox: Arc::clone(&config.sandbox),
            git: daemon.git().await,
            path: daemon.agents().env().await.path,
            home: home.canonicalize()?,
            tako_home: config.home.canonicalize()?,
            folder: folder.to_path_buf(),
            repo_folders: folders_of(daemon, &test.repo),
            test,
            commit,
        };
        attempt.is_trusted(daemon).await?;
        Ok(attempt)
    }

    async fn is_trusted(&self, daemon: &Daemon) -> io::Result<()> {
        let agents = daemon.agents().repo_config();
        let (home, repo) = (config_home(daemon), self.test.repo.clone());
        let folder = self.folder.clone();
        let state =
            blocking(move || Ok(check::look(&home, &folder, Some(&repo), &agents).state)).await?;
        if lets_config_run(state) {
            Ok(())
        } else {
            Err(io::Error::other("you don't trust the repo as it is now"))
        }
    }

    async fn your_file(self: &Arc<Attempt>, text: String) -> io::Result<(String, String)> {
        let attempt = Arc::clone(self);
        blocking(move || {
            let ProvenTest { source, code, .. } = &attempt.test;
            let commit = Commit::open(&attempt.git, &attempt.folder, &attempt.commit)?;
            let file = commit.text(Path::new(&source.path))?;
            let filled = match attempt.test.format {
                Format::Drill => Body::in_file(code, source, &file)
                    .and_then(|body| Some((body.fill(&file, &text)?, body.says))),
                _ => Gap::find(code, source, &file)
                    .and_then(|gap| Some((gap.fill(&file, &text)?, gap.says))),
            };
            let (filled, says) =
                filled.ok_or_else(|| io::Error::other("the code around the gap differs"))?;
            Ok((says, filled))
        })
        .await
    }

    async fn run(
        self: &Arc<Attempt>,
        yours: Option<String>,
        limit: Duration,
        stop: &mut Stop,
    ) -> io::Result<Ran> {
        let (attempt, stopped) = (Arc::clone(self), stop.clone());
        let prepared = blocking(move || attempt.prepare(yours.as_deref(), &stopped)).await?;
        let Prepared {
            room,
            command,
            confined,
            folder,
        } = prepared;
        let keep = |process, started| room.keep_the_leader(process, started);
        let ran = program::run(&command, &folder, &confined, limit, stop, keep).await;
        let is_gone = ran.as_ref().map_or(true, |ran| ran.is_gone);
        if is_gone {
            blocking(move || {
                room.delete();
                Ok(())
            })
            .await?;
        } else {
            tracing::warn!("a practice test still runs, so its copy stays until takod starts");
        }
        ran
    }

    fn prepare(&self, yours: Option<&str>, stop: &Stop) -> io::Result<Prepared> {
        if let SandboxState::Missing(reason) = self.sandbox.check() {
            return Err(io::Error::other(reason));
        }
        let folders = TestFolders {
            home: self.home.clone(),
            tako_home: self.tako_home.clone(),
            own: Room::free_folder(&self.tako_home)?,
            repo_folders: self.repo_folders.clone(),
        };
        let room = Room::new(&folders)?;
        match self.fill(&folders, yours, stop) {
            Ok((command, confined, folder)) => Ok(Prepared {
                room,
                command,
                confined,
                folder,
            }),
            Err(error) => {
                room.delete();
                Err(error)
            }
        }
    }

    fn fill(
        &self,
        folders: &TestFolders,
        yours: Option<&str>,
        stop: &Stop,
    ) -> io::Result<(Command, Confined, PathBuf)> {
        let commit = Commit::open(&self.git, &self.folder, &self.commit)?;
        let yours = yours.map(|text| WithYourLine {
            path: Path::new(&self.test.source.path),
            text,
        });
        commit.copy_to(&folders.copy(), yours.as_ref(), stop)?;
        let folder = real_folder_in(&folders.copy(), &self.test.folder)?;
        let command = test_command(&self.test.command, &self.path, folders);
        let wrapped = self.sandbox.wrap(command, &test_policy(folders));
        let confined = Confined::to(&folders.copy(), &folders.own)?;
        Ok((wrapped.map_err(io::Error::other)?, confined, folder))
    }
}

fn config_home(daemon: &Daemon) -> PathBuf {
    daemon.config().home.clone()
}

fn folders_of(daemon: &Daemon, repo: &RepoId) -> Vec<PathBuf> {
    let repos = daemon.list_repos().repos.into_iter();
    let own = repos.filter(|listed| listed.repo == *repo);
    let folders = own.flat_map(|listed| listed.folders);
    folders
        .filter_map(|folder| folder.canonicalize().ok())
        .collect()
}

fn real_folder_in(copy: &Path, folder: &Path) -> io::Result<PathBuf> {
    let mut real = copy.to_path_buf();
    for part in folder.components() {
        let Component::Normal(name) = part else {
            return Err(io::Error::other(
                "the folder of the test is outside its repo",
            ));
        };
        real.push(name);
        if !real.symlink_metadata()?.is_dir() {
            return Err(io::ErrorKind::NotADirectory.into());
        }
    }
    Ok(real)
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> io::Result<T> + Send + 'static,
) -> io::Result<T> {
    let done = tokio::task::spawn_blocking(work).await;
    done.map_err(io::Error::other)?
}

#[cfg(all(test, target_os = "macos"))]
mod real_sandbox;
#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::symlink;

    use super::*;

    #[test]
    fn a_test_starts_only_in_a_real_folder_of_its_copy() {
        let own = tempfile::tempdir().unwrap();
        let copy = own.path().join("tries/copy");
        fs::create_dir_all(copy.join("web/src")).unwrap();
        fs::write(copy.join("file"), "").unwrap();
        symlink(own.path(), copy.join("link")).unwrap();
        let of = |folder: &str| real_folder_in(&copy, Path::new(folder)).ok();
        assert_eq!(of(""), Some(copy.clone()));
        assert_eq!(of("web/src"), Some(copy.join("web/src")));
        for outside in [
            "..",
            "../..",
            "web/../..",
            "./web",
            "/",
            "/etc",
            "link",
            "file",
            "api",
        ] {
            assert_eq!(of(outside), None, "{outside}");
        }
    }
}
