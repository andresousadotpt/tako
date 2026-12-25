use std::io;
use std::path::{Component, Path, PathBuf};

use tako_protocol::language_server::Language;

use super::cant_edit::{CantEdit, NotAllowed};
use crate::git::{Git, GitError, ignored};
use crate::language_servers::choices::FolderKind;
use crate::language_servers::place::Place;
use crate::language_servers::program_files::{
    Found, has_a_git_folder, is_named_like_a_program_file, real_place,
};
use crate::worktrees::WORKTREES;

const GIT: &str = ".git";
const NO_ANSWER_FROM_GIT: &str = "tako can't ask git which files it ignores.";

pub struct AllowedPaths<'a> {
    pub place: &'a Place,
    pub home: &'a Path,
    pub git: &'a Git,
    pub asked: &'a Path,
    pub program_files: &'a dyn Fn() -> io::Result<Found>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RealPath {
    pub given: PathBuf,
    pub real: PathBuf,
}

impl AllowedPaths<'_> {
    pub fn real(&self, path: &Path) -> Option<PathBuf> {
        let is_plain = path.is_absolute()
            && path
                .components()
                .all(|part| !matches!(part, Component::ParentDir));
        is_plain.then(|| real_place(path)).flatten()
    }

    pub fn check(&self, paths: &[PathBuf]) -> Result<(), CantEdit> {
        let real: Vec<RealPath> = paths
            .iter()
            .map(|path| RealPath {
                given: path.clone(),
                real: self.real(path).unwrap_or_default(),
            })
            .filter(|path| path.real != self.asked)
            .collect();
        refuse(NotAllowed::OutsideTheWorktree, &real, |path| {
            !self.is_inside(&path.real)
        })?;
        self.refuse_ignored(&real)?;
        let found = self.found_program_files(&real)?;
        refuse(NotAllowed::ProgramFile, &real, |path| {
            is_named_like_a_program_file(self.shown(&path.real))
                || found.as_ref().is_some_and(|found| found.reads(&path.real))
        })
    }

    fn is_inside(&self, real: &Path) -> bool {
        let Ok(inside) = real.strip_prefix(&self.place.real_folder) else {
            return false;
        };
        let worktrees = real_place(&self.home.join(WORKTREES));
        let is_another_arms_worktree = self.place.kind == FolderKind::YourFolder
            && worktrees.is_none_or(|worktrees| real.starts_with(worktrees));
        !inside.as_os_str().is_empty()
            && !has_a_git_folder(inside)
            && !is_another_arms_worktree
            && !self.is_in_another_repo(real)
    }

    fn is_in_another_repo(&self, real: &Path) -> bool {
        real.ancestors()
            .take_while(|folder| *folder != self.place.real_folder)
            .any(|folder| folder.join(GIT).symlink_metadata().is_ok())
    }

    fn refuse_ignored(&self, paths: &[RealPath]) -> Result<(), CantEdit> {
        if paths.is_empty() {
            return Ok(());
        }
        let shown: Option<Vec<&str>> = paths
            .iter()
            .map(|path| self.shown(&path.real).to_str())
            .collect();
        let ignored = shown
            .and_then(|shown| self.ignored_by_git(&shown).ok())
            .ok_or_else(|| CantEdit::Refused(NO_ANSWER_FROM_GIT.to_string()))?;
        refuse(NotAllowed::IgnoredByGit, paths, |path| {
            ignored
                .iter()
                .any(|ignored| Path::new(ignored) == self.shown(&path.real))
        })
    }

    fn ignored_by_git(&self, paths: &[&str]) -> Result<Vec<String>, GitError> {
        let is_a_repo = matches!(&self.place.repo, Some(repo) if !repo.is_a_folder());
        let folder = &self.place.real_folder;
        if is_a_repo {
            ignored::ignored(self.git, folder, paths)
        } else {
            ignored::ignored_if_in_a_repo(self.git, folder, paths)
        }
    }

    fn found_program_files(&self, paths: &[RealPath]) -> Result<Option<Found>, CantEdit> {
        let only_code = paths.iter().all(|path| Language::of(&path.real).is_some());
        if only_code {
            return Ok(None);
        }
        (self.program_files)()
            .map(Some)
            .map_err(|error| CantEdit::Refused(error.to_string()))
    }

    fn shown<'a>(&self, real: &'a Path) -> &'a Path {
        real.strip_prefix(&self.place.real_folder).unwrap_or(real)
    }
}

fn refuse(
    why: NotAllowed,
    paths: &[RealPath],
    is_refused: impl Fn(&RealPath) -> bool,
) -> Result<(), CantEdit> {
    let refused: Vec<&RealPath> = paths.iter().filter(|path| is_refused(path)).collect();
    match refused.first() {
        None => Ok(()),
        Some(first) => Err(CantEdit::NotAllowed {
            why,
            path: first.given.clone(),
            files: refused.len(),
        }),
    }
}
