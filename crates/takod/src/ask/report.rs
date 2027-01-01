use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use tako_platform::system;
use tako_protocol::arm::ArmId;
use tako_protocol::ask::{ErrorSource, ShownError};
use tako_protocol::pull_request::link::PullRequestLink;
use tako_protocol::schedule::{RunId, RunOutcome, ScheduleId, ScheduleRun};
use tako_protocol::storage::{FileError, RepoId};
use tako_protocol::types::SessionId;
use tako_protocol::{RpcError, VERSION};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use super::template::ErrorReport;
use crate::attach_methods::arm_record;
use crate::business_knowledge;
use crate::comeback_methods::worktree_of;
use crate::daemon::Daemon;
use crate::file_methods;
use crate::schedule_methods;
use crate::scratch;
use crate::sessions::file::{ArmRecord, SessionFile};
use crate::worktrees::live;

const REPO_CONFIG_FOLDERS: [&str; 2] = [".tako", ".agents"];
const GIT_ENTRY: &str = ".git";
const RUNS_SHOWN: usize = 2;

pub fn fill(
    daemon: &Daemon,
    source: &ErrorSource,
    shown: &ShownError,
    picked_folder: Option<&Path>,
) -> Result<ErrorReport, RpcError> {
    let at = OffsetDateTime::parse(&shown.at, &Rfc3339)
        .map_err(|_| RpcError::invalid_params("shown"))?;
    let empty = ErrorReport {
        headline: String::new(),
        what: String::new(),
        at,
        command: None,
        exit_code: None,
        duration: None,
        message: shown.message.clone(),
        folder: None,
        repo: None,
        branch: None,
        files: Vec::new(),
        steps: Vec::new(),
        versions: Vec::new(),
        output: shown.output.clone(),
    };
    match source {
        ErrorSource::Arm { arm } => arm_report(daemon, arm, empty),
        ErrorSource::File { path } => file_report(daemon, path, picked_folder, empty),
        ErrorSource::Worktree {
            session,
            worktree,
            path,
        } => worktree_report(daemon, session, worktree, path.as_deref(), empty),
        ErrorSource::Changes { session, repo } => {
            changes_report(daemon, session, repo.as_ref(), empty)
        }
        ErrorSource::Delete { session, repo } => {
            delete_report(daemon, session, repo.as_ref(), empty)
        }
        ErrorSource::Terminal { session, folder } => {
            terminal_report(daemon, session, folder, empty)
        }
        ErrorSource::Push { session, worktree } => push_report(daemon, session, worktree, empty),
        ErrorSource::PullRequest { session } => pull_request_report(daemon, session, empty),
        ErrorSource::BusinessKnowledge { session, repo } => {
            business_knowledge_report(daemon, session, repo, empty)
        }
        ErrorSource::Learner => Ok(ErrorReport {
            headline: "tako can't reset the learner model.".to_string(),
            what: "the reset of the learner model in the tako home folder".to_string(),
            versions: versions(None),
            ..empty
        }),
        ErrorSource::BrainMap { repo } => Ok(ErrorReport {
            headline: "The brain map has a problem.".to_string(),
            what: match repo {
                Some(repo) => format!("the brain map of {}", repo.0),
                None => "the brain map".to_string(),
            },
            versions: versions(None),
            ..empty
        }),
        ErrorSource::Schedule { schedule, run } => schedule_report(daemon, schedule, run, empty),
        ErrorSource::RepoSettings => Ok(ErrorReport {
            headline: "tako can't list your repos.".to_string(),
            what: "the list of repos on the Repos page".to_string(),
            versions: versions(None),
            ..empty
        }),
        ErrorSource::Index => Ok(ErrorReport {
            headline: "The knowledge library has a problem.".to_string(),
            what: "the index of the knowledge library".to_string(),
            versions: versions(None),
            ..empty
        }),
    }
}

fn arm_report(daemon: &Daemon, arm: &ArmId, empty: ErrorReport) -> Result<ErrorReport, RpcError> {
    let work = daemon.arms().last_work(arm);
    let (file, agent, repo, record) = match (arm_record(daemon, arm), &work) {
        (Ok((file, record)), _) => (
            file,
            record.agent.clone(),
            record.repo.clone(),
            Some(record),
        ),
        (Err(_), Some(work)) => (
            daemon.session_file(&work.session)?,
            work.agent.clone(),
            work.repo.clone(),
            None,
        ),
        (Err(not_found), None) => return Err(not_found),
    };
    let steps = work.map(|work| work.steps).unwrap_or_default();
    let steps = match record.as_ref().and_then(ArmRecord::worktree_folder) {
        Some(worktree) => steps
            .iter()
            .map(|step| inside_worktree(step, worktree))
            .collect(),
        None => steps,
    };
    Ok(ErrorReport {
        headline: format!("The arm “{arm}” failed."),
        what: format!("the arm {arm} in the session {}", file.session),
        folder: folder_on_disk(&file, &repo),
        repo: Some(repo),
        branch: record.as_ref().and_then(branch_of),
        steps,
        versions: versions(agent_version(daemon, &agent)),
        ..empty
    })
}

fn worktree_report(
    daemon: &Daemon,
    session: &SessionId,
    worktree: &Path,
    path: Option<&str>,
    empty: ErrorReport,
) -> Result<ErrorReport, RpcError> {
    if path.is_some_and(|path| !stays_inside(path)) {
        return Err(RpcError::invalid_params("source"));
    }
    let not_found = || RpcError::not_found("worktree", &worktree.display().to_string());
    let file = daemon.session_file(session)?;
    if let Some(plain) = live::target_in(&file, worktree).filter(live::Target::is_plain) {
        return plain_folder_report(daemon, &file, &plain, path, empty);
    }
    let Some(record) = file.arms.iter().find(|record| record.works_in(worktree)) else {
        let path = path
            .filter(|_| file.shows(worktree))
            .ok_or_else(not_found)?;
        return their_diff_report(daemon, &file, path, empty);
    };
    let (arm, session) = (&record.arm, &file.session);
    let (headline, what) = match path {
        Some(path) => (
            format!("The diff of “{path}” didn't load."),
            format!("the diff of {path} from the arm {arm} in the session {session}"),
        ),
        None => (
            format!("The worktree of “{arm}” is gone."),
            format!(
                "the worktree {} of the arm {arm} in the session {session}",
                worktree.display()
            ),
        ),
    };
    Ok(ErrorReport {
        headline,
        what,
        folder: folder_on_disk(&file, &record.repo),
        repo: Some(record.repo.clone()),
        branch: branch_of(record),
        files: path.map(str::to_string).into_iter().collect(),
        versions: versions(agent_version(daemon, &record.agent)),
        ..empty
    })
}

fn plain_folder_report(
    daemon: &Daemon,
    file: &SessionFile,
    plain: &live::Target,
    path: Option<&str>,
    empty: ErrorReport,
) -> Result<ErrorReport, RpcError> {
    let (session, folder) = (&file.session, &plain.worktree);
    let (headline, what) = match path {
        Some(path) => (
            format!("The diff of “{path}” didn't load."),
            format!(
                "the diff of {path} in the folder {} in the session {session}",
                folder.display()
            ),
        ),
        None => {
            let name = folder.file_name().unwrap_or(folder.as_os_str()).display();
            (
                format!("The folder “{name}” is gone."),
                format!(
                    "the folder {} of the session {session}, where arms work",
                    folder.display()
                ),
            )
        }
    };
    let agent = plain.arms.first().and_then(|arm| file.arm(arm));
    Ok(ErrorReport {
        headline,
        what,
        folder: Some(folder.clone()).filter(|folder| folder.is_dir()),
        repo: Some(plain.repo.clone()),
        files: path.map(str::to_string).into_iter().collect(),
        versions: versions(agent.and_then(|record| agent_version(daemon, &record.agent))),
        ..empty
    })
}

fn their_diff_report(
    daemon: &Daemon,
    file: &SessionFile,
    path: &str,
    empty: ErrorReport,
) -> Result<ErrorReport, RpcError> {
    let session = &file.session;
    let link = link_of(file)?;
    let repo = live::pull_request(file).map(|theirs| theirs.repo);
    Ok(ErrorReport {
        headline: format!("The diff of “{path}” didn't load."),
        what: format!("the diff of {path} in the pull request {link} in the session {session}"),
        files: vec![path.to_string()],
        ..session_report(daemon, session, repo.as_ref(), empty)?
    })
}

fn pull_request_report(
    daemon: &Daemon,
    session: &SessionId,
    empty: ErrorReport,
) -> Result<ErrorReport, RpcError> {
    let file = daemon.session_file(session)?;
    let link = link_of(&file)?;
    Ok(ErrorReport {
        headline: format!("tako can't open pull request #{}.", link.number),
        what: format!("the pull request {link} in the session {session}"),
        ..session_report(daemon, session, None, empty)?
    })
}

fn link_of(file: &SessionFile) -> Result<&PullRequestLink, RpcError> {
    let theirs = file.pull_request.as_ref();
    theirs
        .map(|theirs| &theirs.link)
        .ok_or_else(|| RpcError::not_found("pull request", &file.session.0))
}

fn changes_report(
    daemon: &Daemon,
    session: &SessionId,
    repo: Option<&RepoId>,
    empty: ErrorReport,
) -> Result<ErrorReport, RpcError> {
    Ok(ErrorReport {
        headline: format!("tako couldn't load the changes in the session “{session}”."),
        what: format!("the changes in the session {session}"),
        ..session_report(daemon, session, repo, empty)?
    })
}

fn delete_report(
    daemon: &Daemon,
    session: &SessionId,
    repo: Option<&RepoId>,
    empty: ErrorReport,
) -> Result<ErrorReport, RpcError> {
    Ok(ErrorReport {
        headline: format!("tako couldn't delete the session “{session}”."),
        what: format!("the delete of the session {session}"),
        ..session_report(daemon, session, repo, empty)?
    })
}

fn business_knowledge_report(
    daemon: &Daemon,
    session: &SessionId,
    repo: &RepoId,
    empty: ErrorReport,
) -> Result<ErrorReport, RpcError> {
    let file = business_knowledge::file::path(&daemon.config().home, repo);
    Ok(ErrorReport {
        headline: "tako can't save a rule.".to_string(),
        what: format!("the business knowledge of {repo}"),
        files: vec![file.display().to_string()],
        ..session_report(daemon, session, Some(repo), empty)?
    })
}

fn session_report(
    daemon: &Daemon,
    session: &SessionId,
    repo: Option<&RepoId>,
    empty: ErrorReport,
) -> Result<ErrorReport, RpcError> {
    let file = daemon.session_file(session)?;
    let folder = match repo {
        Some(repo) => folder_on_disk(&file, repo),
        None => first_folder_on_disk(daemon, &file),
    };
    Ok(ErrorReport {
        folder,
        repo: repo.cloned(),
        versions: versions(None),
        ..empty
    })
}

fn first_folder_on_disk(daemon: &Daemon, file: &SessionFile) -> Option<PathBuf> {
    let on_disk = || file.folders.iter().filter(|folder| folder.is_dir());
    let is_yours = |folder: &&PathBuf| !scratch::holds(&daemon.config().home, folder);
    on_disk().find(is_yours).or(on_disk().next()).cloned()
}

fn terminal_report(
    daemon: &Daemon,
    session: &SessionId,
    folder: &Path,
    empty: ErrorReport,
) -> Result<ErrorReport, RpcError> {
    let file = daemon.session_file(session)?;
    let record = file.arms.iter().find(|record| record.works_in(folder));
    let is_the_sessions = file.folders.iter().any(|known| known == folder);
    if record.is_none() && !is_the_sessions {
        return Err(RpcError::not_found("folder", &folder.display().to_string()));
    }
    let repo = record
        .map(|record| record.repo.clone())
        .or_else(|| file.newest_repo_of(folder).cloned());
    let opens_in = match record {
        Some(record) => folder_on_disk(&file, &record.repo),
        None => Some(folder.to_path_buf()).filter(|folder| folder.is_dir()),
    };
    let name = folder.file_name().unwrap_or(folder.as_os_str()).display();
    Ok(ErrorReport {
        headline: format!("A terminal in “{name}” failed."),
        what: format!(
            "a terminal in {} in the session {session}",
            folder.display()
        ),
        folder: opens_in,
        repo,
        branch: record.and_then(branch_of),
        versions: versions(None),
        ..empty
    })
}

fn push_report(
    daemon: &Daemon,
    session: &SessionId,
    worktree: &Path,
    empty: ErrorReport,
) -> Result<ErrorReport, RpcError> {
    let file = daemon.session_file(session)?;
    let record = file
        .arms
        .iter()
        .find(|record| record.works_in(worktree))
        .ok_or_else(|| RpcError::not_found("worktree", &worktree.display().to_string()))?;
    let saved = daemon.pull_requests().saved(session);
    let failed = saved.repo(worktree).and_then(|repo| repo.failed.as_ref());
    let branch = &worktree_of(record)?.branch;
    Ok(ErrorReport {
        headline: format!("tako couldn't push “{branch}” and open its pull request."),
        what: format!("the pull request of the branch {branch} in the session {session}"),
        command: failed.and_then(|failed| failed.command.clone()),
        exit_code: failed.and_then(|failed| failed.exit),
        folder: folder_on_disk(&file, &record.repo),
        repo: Some(record.repo.clone()),
        branch: Some(branch.clone()),
        versions: versions(None),
        ..empty
    })
}

fn stays_inside(path: &str) -> bool {
    !path.is_empty()
        && Path::new(path)
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
}

fn branch_of(record: &ArmRecord) -> Option<String> {
    record.branch().map(str::to_string)
}

fn folder_on_disk(file: &SessionFile, repo: &RepoId) -> Option<PathBuf> {
    file.folder_of(repo)
        .filter(|folder| folder.is_dir())
        .map(Path::to_path_buf)
}

fn inside_worktree(step: &str, worktree: &Path) -> String {
    step.replace(&format!("{}/", worktree.display()), "")
}

fn file_report(
    daemon: &Daemon,
    path: &Path,
    picked_folder: Option<&Path>,
    empty: ErrorReport,
) -> Result<ErrorReport, RpcError> {
    if !path.is_absolute() {
        return Err(RpcError::invalid_params("source"));
    }
    if picked_folder.is_none() && !path.is_file() {
        return Err(RpcError::not_found("file", &path.display().to_string()));
    }
    let folder = repo_root(path, &daemon.config().home);
    let error = file_error(daemon, path, folder.as_deref());
    let name = folder
        .as_deref()
        .and_then(|folder| path.strip_prefix(folder).ok())
        .unwrap_or(path)
        .display()
        .to_string();
    Ok(ErrorReport {
        headline: format!("The file “{name}” has an error."),
        what: format!("the file {name}"),
        folder,
        files: vec![with_place(&name, error.as_ref())],
        versions: versions(None),
        ..empty
    })
}

fn repo_root(path: &Path, tako_home: &Path) -> Option<PathBuf> {
    if path.starts_with(tako_home) {
        return None;
    }
    let config_folder = path.ancestors().find(|folder| {
        folder
            .file_name()
            .is_some_and(|name| REPO_CONFIG_FOLDERS.iter().any(|known| name == *known))
    })?;
    let root = config_folder.parent()?;
    root.ancestors()
        .any(|folder| folder.join(GIT_ENTRY).exists())
        .then(|| root.to_path_buf())
}

fn file_error(daemon: &Daemon, path: &Path, folder: Option<&Path>) -> Option<FileError> {
    let folders: Vec<PathBuf> = folder.map(Path::to_path_buf).into_iter().collect();
    let settings = daemon.settings().error;
    let checked = file_methods::check_folders(daemon, &folders).errors;
    settings
        .into_iter()
        .chain(checked)
        .find(|error| error.path == path)
}

fn with_place(name: &str, error: Option<&FileError>) -> String {
    let line = error.and_then(|error| error.line);
    let column = error.and_then(|error| error.column);
    match (line, column) {
        (Some(line), Some(column)) => format!("{name}, line {line}, column {column}"),
        (Some(line), None) => format!("{name}, line {line}"),
        _ => name.to_string(),
    }
}

fn agent_version(daemon: &Daemon, agent: &str) -> Option<String> {
    let agents = daemon.agents();
    let version = agents.last_version(agent)?;
    Some(format!("{} {version}", agents.shown_name(agent)))
}

fn versions(agent: Option<String>) -> Vec<String> {
    [
        Some(format!("tako {VERSION}")),
        agent,
        system::os_version().map(|version| format!("macOS {version}")),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn schedule_report(
    daemon: &Daemon,
    schedule: &ScheduleId,
    run: &RunId,
    empty: ErrorReport,
) -> Result<ErrorReport, RpcError> {
    let output = schedule_methods::text_of(daemon, schedule, run)?;
    let mut runs = schedule_methods::runs_of(daemon, schedule)
        .into_iter()
        .skip_while(|one| one.id != *run);
    let this_run = runs
        .next()
        .ok_or_else(|| RpcError::not_found("run", &run.0))?;
    let name = schedule.shown_name();
    Ok(ErrorReport {
        headline: format!("The schedule “{name}” failed."),
        what: format!("the schedule “{name}”"),
        command: Some(this_run.command),
        exit_code: match this_run.outcome {
            RunOutcome::Exited { code } => Some(code),
            _ => None,
        },
        duration: this_run.took_ms.map(Duration::from_millis),
        folder: Some(this_run.folder).filter(|folder| folder.is_dir()),
        repo: schedule.repo.clone(),
        steps: runs_before(&runs.collect::<Vec<_>>()).into_iter().collect(),
        versions: versions(None),
        output,
        ..empty
    })
}

fn runs_before(newest_first: &[ScheduleRun]) -> Option<String> {
    let passed = |run: &&ScheduleRun| run.outcome == RunOutcome::Exited { code: 0 };
    let right_before: Vec<String> = newest_first
        .iter()
        .take_while(passed)
        .take(RUNS_SHOWN)
        .filter_map(day_of)
        .collect();
    match right_before.as_slice() {
        [] => {
            let day = newest_first.iter().find(passed).and_then(day_of)?;
            Some(format!("the last run that passed was on {day}."))
        }
        [day] => Some(format!("the run on {day} passed.")),
        days => Some(format!("the runs on {} passed.", days.join(" and "))),
    }
}

fn day_of(run: &ScheduleRun) -> Option<String> {
    let started: Timestamp = run.started.parse().ok()?;
    let started = started.to_zoned_datetime(TimeZone::system());
    Some(started.strftime("%a %-d %b").to_string())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use serde_json::json;
    use tako_protocol::code;
    use tako_protocol::schedule::RunCause;

    use super::*;
    use crate::agents::env::AgentEnv;
    use crate::arms::place::Place;
    use crate::config::Config;
    use crate::sessions::file::FirstWrite;
    use crate::worktrees::Worktree;

    struct Setup {
        daemon: Daemon,
        folders: tempfile::TempDir,
    }

    impl Setup {
        fn new() -> Setup {
            let folders = tempfile::tempdir().unwrap();
            let home = folders.path().join(".tako");
            fs::create_dir_all(home.join("sessions")).unwrap();
            fs::create_dir_all(folders.path().join("api/.git")).unwrap();
            Setup {
                daemon: Daemon::new(Config::new(home)),
                folders,
            }
        }

        fn repo_folder(&self) -> PathBuf {
            self.folders.path().join("api")
        }

        fn open_session(&self) -> SessionId {
            let session = self
                .daemon
                .open_session(vec![self.repo_folder()], None)
                .unwrap();
            self.daemon
                .add_repos(&session, &[(self.repo_folder(), Some(repo()))]);
            session
        }

        fn write(&self, path: &str, text: &str) -> PathBuf {
            let path = self.folders.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, text).unwrap();
            path
        }

        fn fill(&self, source: &ErrorSource) -> Result<ErrorReport, RpcError> {
            fill(&self.daemon, source, &shown(), None)
        }
    }

    fn repo() -> RepoId {
        RepoId("github.com/acme/api".to_string())
    }

    fn run_on(day: u8, outcome: RunOutcome) -> ScheduleRun {
        let started = format!("2026-12-{day:02}T12:00:00Z");
        ScheduleRun {
            id: RunId(started.clone()),
            cause: RunCause::You,
            started,
            command: "./backup.sh".to_string(),
            folder: PathBuf::from("/repos/api"),
            outcome,
            took_ms: Some(1000),
            lost_output: false,
            seen: false,
        }
    }

    #[test]
    fn a_failed_schedule_says_which_runs_before_it_passed() {
        let passed = |day| run_on(day, RunOutcome::Exited { code: 0 });
        let failed = |day| run_on(day, RunOutcome::Exited { code: 1 });
        for (newest_first, says) in [
            (vec![], None),
            (vec![failed(7)], None),
            (
                vec![passed(7), failed(6)],
                Some("the run on Mon 7 Dec passed."),
            ),
            (
                vec![passed(7), passed(6), passed(5)],
                Some("the runs on Mon 7 Dec and Sun 6 Dec passed."),
            ),
            (
                vec![failed(7), passed(6), passed(5)],
                Some("the last run that passed was on Sun 6 Dec."),
            ),
        ] {
            assert_eq!(runs_before(&newest_first).as_deref(), says);
        }
    }

    fn shown() -> ShownError {
        ShownError {
            message: "fake stopped.".to_string(),
            output: "exit 9".to_string(),
            at: "2026-12-21T10:42:00+01:00".to_string(),
        }
    }

    fn record(arm: &ArmId) -> ArmRecord {
        ArmRecord {
            arm: arm.clone(),
            agent: "fake".to_string(),
            agent_session: None,
            old_thread: None,
            repo: repo(),
            place: Some(Place::Worktree(Worktree {
                worktree: PathBuf::from("/worktrees/fake-1"),
                branch: format!("tako/api/{arm}"),
                base: "9f2c1e0".to_string(),
                base_branch: None,
            })),
            merged_at: None,
            context: None,
            knowledge: None,
            queue: Vec::new(),
            model: None,
            failure: None,
            attached: None,
            before_cli: None,
            limits: None,
            rules: None,
        }
    }

    #[test]
    fn an_arm_fills_its_folder_branch_and_last_steps() {
        let setup = Setup::new();
        let session = setup.open_session();
        let (arm, _commands) = setup.daemon.arms().add(&session, &repo(), "fake");
        setup
            .daemon
            .change_session(&session, |file| file.arms.push(record(&arm)));
        for (id, title) in [
            ("1", "Read README.md"),
            ("2", "Read /worktrees/fake-1/src/a.rs"),
            ("3", "Edit src/a.rs"),
            ("4", "Run cargo test"),
        ] {
            let update = json!({"sessionUpdate": "tool_call", "toolCallId": id, "title": title});
            setup.daemon.arms().record(&arm, &update);
        }
        setup.daemon.arms().remove(&arm);
        let report = setup.fill(&ErrorSource::Arm { arm }).unwrap();
        assert_eq!(report.headline, "The arm “fake-1” failed.");
        assert_eq!(report.what, "the arm fake-1 in the session api");
        assert_eq!(report.folder, Some(setup.repo_folder()));
        assert_eq!(report.repo, Some(repo()));
        assert_eq!(report.branch.as_deref(), Some("tako/api/fake-1"));
        assert_eq!(
            report.steps,
            ["Read src/a.rs", "Edit src/a.rs", "Run cargo test"]
        );
        assert_eq!(report.message, "fake stopped.");
        assert_eq!(report.output, "exit 9");
        assert_eq!(report.versions[0], format!("tako {VERSION}"));
    }

    #[test]
    fn an_arm_that_failed_before_its_worktree_has_no_branch() {
        let setup = Setup::new();
        let session = setup.open_session();
        let (arm, _commands) = setup.daemon.arms().add(&session, &repo(), "fake");
        setup.daemon.arms().remove(&arm);
        let report = setup.fill(&ErrorSource::Arm { arm }).unwrap();
        assert_eq!(report.folder, Some(setup.repo_folder()));
        assert_eq!(report.branch, None);
    }

    #[test]
    fn the_versions_show_the_agents_shown_name() {
        let setup = Setup::new();
        setup.write(".tako/agents/fake.yaml", FAKE_ADAPTER);
        setup.write(
            ".tako/adapters/fake-acp@0.118.1/node_modules/fake/package.json",
            r#"{"version": "2.1.0"}"#,
        );
        assert_eq!(versions_of_a_failed_arm(&setup)[1], "Fake Agent 2.1.0");
    }

    #[test]
    fn an_unknown_agent_version_shows_the_adapters_and_says_so() {
        let setup = Setup::new();
        setup.write(".tako/agents/fake.yaml", FAKE_ADAPTER);
        assert_eq!(
            versions_of_a_failed_arm(&setup)[1],
            "Fake Agent adapter 0.118.1"
        );
    }

    const FAKE_ADAPTER: &str = "name: fake\nshown_name: Fake Agent\nstart:\n    adapter: fake-acp\n    version: 0.118.1\n    sha256: a10882f537929c6dd27214d4a6791ef3c5a7b663c3f4e1ac8c072780c44332f9\n    agent_version: { package: fake, pointer: /version }\n";

    fn versions_of_a_failed_arm(setup: &Setup) -> Vec<String> {
        let agents = setup.daemon.agents();
        agents.reload();
        agents.describe(&agents.snapshot("fake").unwrap(), &AgentEnv::default());
        let session = setup.open_session();
        let (arm, _commands) = setup.daemon.arms().add(&session, &repo(), "fake");
        setup.daemon.arms().remove(&arm);
        setup.fill(&ErrorSource::Arm { arm }).unwrap().versions
    }

    #[test]
    fn an_arm_nobody_knows_is_not_found() {
        let setup = Setup::new();
        let arm = ArmId("fake-9".to_string());
        let error = setup.fill(&ErrorSource::Arm { arm }).unwrap_err();
        assert_eq!(error.code, code::NOT_FOUND);
    }

    #[test]
    fn a_file_in_a_repo_gives_the_repo_root_and_its_place() {
        let setup = Setup::new();
        let path = setup.write(
            "api/.tako/permissions.yaml",
            "allow:\n    - run(npm test *)\n    - exec(ls)\n",
        );
        let report = setup.fill(&ErrorSource::File { path }).unwrap();
        assert_eq!(report.folder, Some(setup.repo_folder()));
        assert_eq!(
            report.headline,
            "The file “.tako/permissions.yaml” has an error."
        );
        assert_eq!(report.files, [".tako/permissions.yaml, line 3, column 7"]);
    }

    #[test]
    fn a_file_in_a_folder_with_no_repo_gives_no_folder() {
        let setup = Setup::new();
        let path = setup.write("notes/.tako/permissions.yaml", "allow: [\n");
        let report = setup.fill(&ErrorSource::File { path }).unwrap();
        assert_eq!(report.folder, None);
    }

    #[test]
    fn a_file_in_the_tako_home_gives_no_folder() {
        let setup = Setup::new();
        let path = setup.write(".tako/settings.yaml", "notify: [\n");
        setup.daemon.reload_settings();
        let report = setup
            .fill(&ErrorSource::File { path: path.clone() })
            .unwrap();
        assert_eq!(report.folder, None);
        let file = &report.files[0];
        assert!(file.starts_with(&path.display().to_string()), "{file}");
        assert!(file.contains(", line "), "{file}");
    }

    #[test]
    fn a_library_that_stopped_gives_what_the_app_showed_and_no_folder() {
        let setup = Setup::new();
        let report = setup.fill(&ErrorSource::Index).unwrap();
        assert_eq!(report.headline, "The knowledge library has a problem.");
        assert_eq!(report.message, "fake stopped.");
        assert_eq!((report.folder, report.files), (None, Vec::new()));
    }

    #[test]
    fn a_learner_model_that_cant_reset_gives_what_the_app_showed() {
        let report = Setup::new().fill(&ErrorSource::Learner).unwrap();
        assert_eq!(report.headline, "tako can't reset the learner model.");
        assert_eq!(report.message, "fake stopped.");
    }

    #[test]
    fn a_repo_list_that_fails_gives_what_the_app_showed() {
        let report = Setup::new().fill(&ErrorSource::RepoSettings).unwrap();
        assert_eq!(report.headline, "tako can't list your repos.");
        assert_eq!(report.message, "fake stopped.");
    }

    #[test]
    fn a_missing_file_is_not_found() {
        let setup = Setup::new();
        let path = setup.folders.path().join("api/.tako/gone.yaml");
        let error = setup.fill(&ErrorSource::File { path }).unwrap_err();
        assert_eq!(error.code, code::NOT_FOUND);
    }

    #[test]
    fn a_missing_file_with_a_folder_gives_a_report() {
        let setup = Setup::new();
        let path = setup.folders.path().join("api/lib/gone.ts");
        let source = ErrorSource::File { path: path.clone() };
        let folder = setup.repo_folder();
        let report = fill(&setup.daemon, &source, &shown(), Some(&folder)).unwrap();
        assert_eq!(report.message, "fake stopped.");
        assert_eq!(report.files, [path.display().to_string()]);
    }

    fn open_worktree(setup: &Setup) -> PathBuf {
        let session = setup.open_session();
        let arm = ArmId("fake-1".to_string());
        setup
            .daemon
            .change_session(&session, |file| file.arms.push(record(&arm)));
        record(&arm).worktree().unwrap().worktree.clone()
    }

    #[test]
    fn a_file_whose_diff_failed_doesnt_have_to_exist() {
        let setup = Setup::new();
        let worktree = open_worktree(&setup);
        let path = Some("src/deleted file.ts".to_string());
        let report = setup
            .fill(&ErrorSource::Worktree {
                session: SessionId("api".to_string()),
                worktree,
                path,
            })
            .unwrap();
        assert_eq!(
            report.headline,
            "The diff of “src/deleted file.ts” didn't load."
        );
        assert_eq!(
            report.what,
            "the diff of src/deleted file.ts from the arm fake-1 in the session api"
        );
        assert_eq!(report.files, ["src/deleted file.ts"]);
        assert_eq!(report.folder, Some(setup.repo_folder()));
        assert_eq!(report.repo, Some(repo()));
        assert_eq!(report.branch.as_deref(), Some("tako/api/fake-1"));
        assert_eq!(report.output, "exit 9");
    }

    #[test]
    fn a_gone_worktree_gives_its_arm_and_its_place() {
        let setup = Setup::new();
        let worktree = open_worktree(&setup);
        assert!(!worktree.exists());
        let report = setup
            .fill(&ErrorSource::Worktree {
                session: SessionId("api".to_string()),
                worktree,
                path: None,
            })
            .unwrap();
        assert_eq!(report.headline, "The worktree of “fake-1” is gone.");
        assert_eq!(
            report.what,
            "the worktree /worktrees/fake-1 of the arm fake-1 in the session api"
        );
        assert!(report.files.is_empty());
        assert_eq!(report.folder, Some(setup.repo_folder()));
    }

    #[test]
    fn a_plain_folder_gives_its_session_and_no_branch() {
        let setup = Setup::new();
        let session = setup.open_session();
        let folder = setup.folders.path().join("course");
        let arm = ArmId("fake-1".to_string());
        let in_your_folder = ArmRecord {
            place: Some(Place::YourFolder {
                your_folder: folder.clone(),
            }),
            ..record(&arm)
        };
        let first_write = FirstWrite {
            folder: folder.clone(),
            arm,
            commit: "9f2c1e0".to_string(),
            at: "2026-12-25T14:02:00Z".to_string(),
            is_said: true,
            started_again: false,
            last_write: None,
            undone: None,
        };
        setup.daemon.change_session(&session, |file| {
            file.arms.push(in_your_folder);
            file.first_writes.push(first_write);
        });
        let source = |path: Option<&str>| ErrorSource::Worktree {
            session: session.clone(),
            worktree: folder.clone(),
            path: path.map(str::to_string),
        };

        let gone = setup.fill(&source(None)).unwrap();
        assert_eq!(gone.headline, "The folder “course” is gone.");
        assert_eq!((gone.folder, gone.branch), (None, None));

        fs::create_dir(&folder).unwrap();
        let failed = setup.fill(&source(Some("notes.md"))).unwrap();
        assert_eq!(failed.headline, "The diff of “notes.md” didn't load.");
        assert_eq!(failed.folder, Some(folder.clone()));
        assert_eq!(failed.files, ["notes.md"]);
    }

    #[test]
    fn a_failed_delete_gives_its_session_and_the_repo_that_failed() {
        let setup = Setup::new();
        let session = setup.open_session();
        for named in [Some(repo()), None] {
            let source = ErrorSource::Delete {
                session: session.clone(),
                repo: named.clone(),
            };
            let report = setup.fill(&source).unwrap();
            assert_eq!(report.headline, "tako couldn't delete the session “api”.");
            assert_eq!(report.what, "the delete of the session api");
            assert_eq!(report.folder, Some(setup.repo_folder()));
            assert_eq!(report.repo, named);
            assert_eq!(report.output, "exit 9");
        }
    }

    #[test]
    fn changes_that_didnt_load_give_the_session_and_the_repo_that_failed() {
        let setup = Setup::new();
        let session = setup.open_session();
        for named in [Some(repo()), None] {
            let source = ErrorSource::Changes {
                session: session.clone(),
                repo: named.clone(),
            };
            let report = setup.fill(&source).unwrap();
            assert_eq!(
                report.headline,
                "tako couldn't load the changes in the session “api”."
            );
            assert_eq!(report.what, "the changes in the session api");
            assert_eq!(report.folder, Some(setup.repo_folder()));
            assert_eq!(report.repo, named);
            assert_eq!(report.output, "exit 9");
        }
        let unknown = ErrorSource::Changes {
            session: SessionId("gone".to_string()),
            repo: None,
        };
        assert_eq!(setup.fill(&unknown).unwrap_err().code, code::NOT_FOUND);
    }

    #[test]
    fn a_terminal_opens_in_its_folder() {
        let setup = Setup::new();
        let session = setup.open_session();
        let folder = setup.repo_folder();
        let report = setup
            .fill(&ErrorSource::Terminal {
                session,
                folder: folder.clone(),
            })
            .unwrap();
        assert_eq!(report.headline, "A terminal in “api” failed.");
        assert_eq!(report.repo, Some(repo()));
        assert_eq!(report.branch, None);
        assert_eq!(report.folder, Some(folder));
    }

    #[test]
    fn a_terminal_in_a_worktree_opens_in_the_repos_folder() {
        let setup = Setup::new();
        let worktree = open_worktree(&setup);
        let report = setup
            .fill(&ErrorSource::Terminal {
                session: SessionId("api".to_string()),
                folder: worktree,
            })
            .unwrap();
        assert_eq!(report.folder, Some(setup.repo_folder()));
        assert_eq!(report.branch.as_deref(), Some("tako/api/fake-1"));
    }

    #[test]
    fn a_terminal_outside_the_session_is_not_found() {
        let setup = Setup::new();
        let session = setup.open_session();
        for folder in [setup.folders.path().to_path_buf(), PathBuf::from("/etc")] {
            let source = ErrorSource::Terminal {
                session: session.clone(),
                folder,
            };
            assert_eq!(setup.fill(&source).unwrap_err().code, code::NOT_FOUND);
        }
    }

    #[test]
    fn a_failed_delete_in_a_gone_repo_has_no_folder() {
        let setup = Setup::new();
        let session = setup.open_session();
        fs::remove_dir_all(setup.repo_folder()).unwrap();
        let source = ErrorSource::Delete {
            session,
            repo: Some(repo()),
        };
        assert_eq!(setup.fill(&source).unwrap().folder, None);
    }

    #[test]
    fn the_delete_of_a_session_nobody_knows_is_not_found() {
        let source = ErrorSource::Delete {
            session: SessionId("gone".to_string()),
            repo: None,
        };
        let error = Setup::new().fill(&source).unwrap_err();
        assert_eq!(error.code, code::NOT_FOUND);
    }

    #[test]
    fn a_worktree_no_session_has_is_not_found() {
        let setup = Setup::new();
        let known = open_worktree(&setup);
        for worktree in [setup.repo_folder(), known.join("src"), known.join("..")] {
            let error = setup
                .fill(&ErrorSource::Worktree {
                    session: SessionId("api".to_string()),
                    worktree,
                    path: None,
                })
                .unwrap_err();
            assert_eq!(error.code, code::NOT_FOUND);
        }
    }

    #[test]
    fn a_path_that_leaves_the_worktree_is_refused() {
        let setup = Setup::new();
        let worktree = open_worktree(&setup);
        for path in ["", "/etc/hosts", "..", "../other/a.ts", "src/../../a.ts"] {
            let source = ErrorSource::Worktree {
                session: SessionId("api".to_string()),
                worktree: worktree.clone(),
                path: Some(path.to_string()),
            };
            let error = setup.fill(&source).unwrap_err();
            assert_eq!(error.code, code::INVALID_PARAMS, "{path}");
        }
    }

    #[test]
    fn a_time_that_isnt_rfc_3339_is_refused() {
        let setup = Setup::new();
        let shown = ShownError {
            at: "yesterday".to_string(),
            ..shown()
        };
        let source = ErrorSource::Arm {
            arm: ArmId("fake-1".to_string()),
        };
        let error = fill(&setup.daemon, &source, &shown, None).unwrap_err();
        assert_eq!(error.code, code::INVALID_PARAMS);
    }
}
