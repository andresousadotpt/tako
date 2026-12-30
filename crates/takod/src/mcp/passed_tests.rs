use std::path::{Component, Path, PathBuf};

use tako_protocol::storage::RepoId;

use crate::daemon::Daemon;
use crate::learning::calls_of;
use crate::loops::record::{RunArm, TaskRun};
use crate::practice::Passed;

pub(super) fn passed_in(
    daemon: &Daemon,
    run: &TaskRun,
    repo: &RepoId,
    command: &str,
) -> Option<Passed> {
    let (_, place) = run.places.iter().find(|(own, _)| own == repo)?;
    let mut last_runs = Vec::new();
    for RunArm { arm, .. } in run.arms.iter().filter(|arm| arm.repo == *repo) {
        let (calls, requests) = calls_of(daemon, arm)?;
        if let Some(last) = calls.last_run(command, requests.as_ref()) {
            last_runs.push(RunOfAnArm {
                started: daemon.arms().start_of_call(arm, &last.call),
                passed_in: last.passed_in,
            });
        }
    }
    let ran_in = newest_passed_in(last_runs)?;
    Some(Passed {
        command: command.to_string(),
        repo: repo.clone(),
        folder: inside(place.folder(), &ran_in)?,
    })
}

struct RunOfAnArm {
    started: Option<u64>,
    passed_in: Option<PathBuf>,
}

fn newest_passed_in(last_runs: Vec<RunOfAnArm>) -> Option<PathBuf> {
    let (known, unclear): (Vec<_>, Vec<_>) =
        last_runs.into_iter().partition(|run| run.started.is_some());
    let newest = known.into_iter().max_by_key(|run| run.started);
    let may_be_newest = unclear.into_iter().chain(newest);
    let passed: Option<Vec<PathBuf>> = may_be_newest.map(|run| run.passed_in).collect();
    passed?.pop()
}

fn inside(place: &Path, ran_in: &Path) -> Option<PathBuf> {
    let folder = if ran_in.is_absolute() {
        let real = place.canonicalize().ok();
        let real = real.as_deref().unwrap_or(place);
        let in_the_place = ran_in.strip_prefix(place);
        in_the_place.or_else(|_| ran_in.strip_prefix(real)).ok()?
    } else {
        ran_in
    };
    let parts = folder.components();
    let parts = parts.filter(|part| *part != Component::CurDir);
    parts
        .map(|part| matches!(part, Component::Normal(_)).then_some(part))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ran(started: Option<u64>, passed_in: Option<&str>) -> RunOfAnArm {
        RunOfAnArm {
            started,
            passed_in: passed_in.map(PathBuf::from),
        }
    }

    #[test]
    fn only_the_newest_run_of_all_arms_counts() {
        let api = Some(PathBuf::from("api"));
        assert_eq!(newest_passed_in(Vec::new()), None);
        for (first, second, expected) in [
            (ran(Some(1), None), ran(Some(2), Some("api")), &api),
            (ran(Some(2), Some("api")), ran(Some(1), None), &api),
            (ran(Some(2), None), ran(Some(1), Some("api")), &None),
            (ran(Some(1), Some("web")), ran(Some(2), Some("api")), &api),
        ] {
            assert_eq!(newest_passed_in(vec![first, second]), *expected);
        }
    }

    #[test]
    fn a_run_that_may_be_the_newest_must_have_passed_too() {
        let api = Some(PathBuf::from("api"));
        let passed = || ran(Some(9), Some("api"));
        assert_eq!(newest_passed_in(vec![ran(None, None), passed()]), None);
        assert_eq!(newest_passed_in(vec![passed(), ran(None, None)]), None);
        assert_eq!(
            newest_passed_in(vec![ran(None, Some("api")), passed()]),
            api
        );
        assert_eq!(newest_passed_in(vec![ran(None, Some("api"))]), api);
    }

    #[test]
    fn the_folder_of_a_command_is_inside_its_repo() {
        let place = Path::new("/work/api");
        let of = |ran_in: &str| inside(place, Path::new(ran_in));
        assert_eq!(of(""), Some(PathBuf::new()));
        assert_eq!(of("/work/api"), Some(PathBuf::new()));
        assert_eq!(of("/work/api/web"), Some(PathBuf::from("web")));
        assert_eq!(of("web"), Some(PathBuf::from("web")));
        assert_eq!(of("./web"), Some(PathBuf::from("web")));
        for outside in ["/work", "/work/api2", "/work/api/../web", "../web"] {
            assert_eq!(of(outside), None, "{outside}");
        }
    }
}
