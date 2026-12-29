use std::path::{Component, Path, PathBuf};

use tako_protocol::storage::RepoId;

use crate::daemon::Daemon;
use crate::learning::calls_of;
use crate::loops::record::TaskRun;
use crate::practice::Passed;

pub(super) fn passed_in(
    daemon: &Daemon,
    run: &TaskRun,
    repo: &RepoId,
    command: &str,
) -> Option<Passed> {
    let (_, place) = run.places.iter().find(|(own, _)| own == repo)?;
    let arms = run.arms.iter().rev().filter(|arm| arm.repo == *repo);
    let mut calls = arms.filter_map(|arm| calls_of(daemon, &arm.arm));
    let ran_in = calls.find_map(|(calls, requests)| calls.passed_in(command, requests.as_ref()))?;
    Some(Passed {
        command: command.to_string(),
        repo: repo.clone(),
        folder: inside(place.folder(), &ran_in)?,
    })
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
    let mut parts = parts.filter(|part| *part != Component::CurDir);
    let is_inside = parts.all(|part| matches!(part, Component::Normal(_)));
    is_inside.then(|| folder.components().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_of_a_command_is_inside_its_repo() {
        let place = Path::new("/work/api");
        let of = |ran_in: &str| inside(place, Path::new(ran_in));
        assert_eq!(of(""), Some(PathBuf::new()));
        assert_eq!(of("/work/api"), Some(PathBuf::new()));
        assert_eq!(of("/work/api/web"), Some(PathBuf::from("web")));
        assert_eq!(of("web"), Some(PathBuf::from("web")));
        for outside in ["/work", "/work/api2", "/work/api/../web", "../web"] {
            assert_eq!(of(outside), None, "{outside}");
        }
    }
}
