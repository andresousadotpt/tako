mod disk;
mod plan;
mod put_back;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::MutexGuard;
use std::time::Instant;

use tako_protocol::arm::ArmId;
use tako_protocol::folder::{NotPutBack, WhyNotPutBack};

use self::plan::{Plan, Unit};
use self::put_back::{Folders, PutBack};
use super::at_save::FolderAtSave;
use super::tree::Tree;
use super::yours::{Written, one_arm};
use super::{CantSave, Copies, LeftOut, Save};
use crate::git::{GitError, changes};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Yours {
    Ask,
    Keep,
    Lose(String),
}

#[derive(Debug)]
pub struct Undo<'a> {
    pub written: Written<'a>,
    pub paths: Option<&'a [String]>,
    pub yours: Yours,
    pub give_up_at: Instant,
}

#[derive(Debug)]
pub struct Redo<'a> {
    pub base: &'a str,
    pub before: &'a str,
    pub after: Option<&'a str>,
    pub made_folders: &'a [PathBuf],
    pub give_up_at: Instant,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Done {
    pub before: String,
    pub files: Vec<String>,
    pub not_put_back: Vec<NotPutBack>,
    pub made_folders: Vec<PathBuf>,
    pub after: Option<String>,
}

#[derive(Debug)]
pub enum CantUndo {
    CantSave(CantSave),
    NothingToGoBackTo(Box<Save>),
    YourChanges {
        files: Vec<String>,
        after: Option<ArmId>,
        revision: String,
    },
    TooSlow,
}

struct Now {
    save: Save,
    tree: Tree,
}

impl Copies {
    pub fn undo(&self, undo: &Undo, starts: impl FnOnce(&str) -> String) -> Result<Done, CantUndo> {
        let is_over = self.one_at_a_time();
        let base_commit = undo.written.base;
        let now = self.now(&is_over, base_commit)?;
        let base = self.tree(base_commit)?;
        let at_the_base = FolderAtSave::read(&self.store.at_the_base(), base_commit);
        let renames = changes::between(self.git(), &self.folder, base_commit, &now.save.commit)?;
        let mut plan = Plan::new(&now.tree, &base, &renames);
        if let Some(paths) = undo.paths {
            plan.only(paths, &now.tree, &base);
        }
        let mut not_put_back = plan.leave_alone(|path| {
            is_left_out(&now.save.left_out, path) || was_not_copied(at_the_base.as_ref(), path)
        });
        if undo.paths.is_none() {
            let no_longer_copied = base.paths().filter(|path| {
                is_left_out(&now.save.left_out, path) && !was_not_copied(at_the_base.as_ref(), path)
            });
            not_put_back.extend(no_longer_copied.map(shown));
        }
        self.ask_for_yours(undo, &now, &mut plan)?;
        if Instant::now() >= undo.give_up_at {
            return Err(CantUndo::TooSlow);
        }
        let redo_goes_to = starts(&now.save.commit);
        if redo_goes_to == now.save.commit && !plan.units.is_empty() {
            self.keep_the_folder(&now.save, &self.store.before_the_undo());
        }
        let is_new = |folder: &Path| {
            base.get(folder).is_some()
                || at_the_base
                    .as_ref()
                    .is_some_and(|before| !before.had_folder(folder))
        };
        let put_back = PutBack {
            git: self.git(),
            root: &self.folder,
            now: &now.tree,
            wanted: &base,
            at_the_base: at_the_base.as_ref(),
            as_wanted: at_the_base.as_ref(),
            is_new_folder: &is_new,
        };
        let folders = put_back.every(&plan.units);
        let mut done = self.finish(&is_over, &plan.units, &base, folders);
        done.before = now.save.commit;
        done.add_no_copy(not_put_back);
        Ok(done)
    }

    pub fn redo(&self, redo: &Redo, starts: impl FnOnce()) -> Result<Done, CantUndo> {
        let is_over = self.one_at_a_time();
        let now = self.now(&is_over, redo.before)?;
        let before = self.tree(redo.before)?;
        let changed = match redo.after {
            Some(after) => now.tree.other_paths(&self.tree(after)?),
            None => {
                let base = self.tree(redo.base)?;
                let mut not_back = now.tree.other_paths(&before);
                not_back.retain(|path| now.tree.get(path) != base.get(path));
                not_back
            }
        };
        if !changed.is_empty() {
            return Err(CantUndo::YourChanges {
                files: changed.iter().map(|path| shown(path)).collect(),
                after: None,
                revision: now.save.commit,
            });
        }
        let at_the_base = FolderAtSave::read(&self.store.at_the_base(), redo.base);
        let before_the_undo = FolderAtSave::read(&self.store.before_the_undo(), redo.before);
        let renames = changes::between(self.git(), &self.folder, &now.save.commit, redo.before)?;
        let mut plan = Plan::new(&now.tree, &before, &renames);
        let not_put_back = plan.leave_alone(|path| is_left_out(&now.save.left_out, path));
        if Instant::now() >= redo.give_up_at {
            return Err(CantUndo::TooSlow);
        }
        starts();
        let made: BTreeSet<&Path> = redo.made_folders.iter().map(PathBuf::as_path).collect();
        let put_back = PutBack {
            git: self.git(),
            root: &self.folder,
            now: &now.tree,
            wanted: &before,
            at_the_base: at_the_base.as_ref(),
            as_wanted: before_the_undo.as_ref(),
            is_new_folder: &|folder| made.contains(folder),
        };
        let folders = put_back.every(&plan.units);
        let mut done = self.finish(&is_over, &plan.units, &before, folders);
        done.before = redo.before.to_string();
        done.add_no_copy(not_put_back);
        Ok(done)
    }

    fn now(&self, is_over: &MutexGuard<'_, bool>, needed: &str) -> Result<Now, CantUndo> {
        let save = self.save_now(is_over).map_err(CantUndo::CantSave)?;
        if save.is_first || !self.store.has(needed) {
            return Err(CantUndo::NothingToGoBackTo(Box::new(save)));
        }
        let tree = self.tree(&save.commit)?;
        Ok(Now { save, tree })
    }

    fn tree(&self, commit: &str) -> Result<Tree, GitError> {
        Tree::read(self.git(), &self.folder, commit)
    }

    fn ask_for_yours(&self, undo: &Undo, now: &Now, plan: &mut Plan) -> Result<(), CantUndo> {
        let after_arm = self
            .yours_at(undo.written, &now.save.commit)
            .map_err(CantUndo::CantSave)?;
        let your_paths = after_arm.keys().cloned().collect();
        let yours = plan.units_with(&your_paths);
        if yours.is_empty() {
            return Ok(());
        }
        let is_answered = match &undo.yours {
            Yours::Ask => false,
            Yours::Keep => {
                plan.units.retain(|unit| !unit.has_one_of(&your_paths));
                true
            }
            Yours::Lose(revision) if self.is_a_save(revision) => {
                let after_the_question = now.tree.other_paths(&self.tree(revision)?);
                !yours
                    .iter()
                    .any(|unit| unit.has_one_of(&after_the_question))
            }
            Yours::Lose(_) => false,
        };
        if is_answered {
            return Ok(());
        }
        let arms = yours.iter().flat_map(|unit| &unit.paths);
        let arms = arms.filter_map(|path| after_arm.get(path).cloned());
        Err(CantUndo::YourChanges {
            files: yours.iter().map(Unit::shown).collect(),
            after: Some(one_arm(undo.written.first_arm, arms)),
            revision: now.save.commit.clone(),
        })
    }

    fn is_a_save(&self, commit: &str) -> bool {
        let is_an_id = commit.len() >= 40 && commit.bytes().all(|byte| byte.is_ascii_hexdigit());
        is_an_id && self.store.has(commit)
    }

    fn finish(
        &self,
        is_over: &MutexGuard<'_, bool>,
        units: &[Unit],
        wanted: &Tree,
        folders: Folders,
    ) -> Done {
        let after = self.save_now(is_over).and_then(|save| {
            let tree = self.tree(&save.commit)?;
            Ok((save.commit, tree))
        });
        if let Err(error) = &after {
            tracing::warn!(?error, "can't save the copy after an undo");
        }
        let after = after.ok();
        let mut done = Done {
            made_folders: folders.made,
            ..Done::default()
        };
        for (unit, problem) in units.iter().zip(folders.problems) {
            let is_as_wanted = after.as_ref().is_none_or(|(_, tree)| {
                let mut paths = unit.paths.iter();
                paths.all(|path| tree.get(path) == wanted.get(path))
            });
            let problem = problem.or((!is_as_wanted).then_some(WhyNotPutBack::ChangedAgain));
            match problem {
                None => done.files.push(unit.shown()),
                Some(why) => done.not_put_back.push(NotPutBack {
                    path: unit.shown(),
                    why,
                }),
            }
        }
        done.after = after.map(|(commit, _)| commit);
        done
    }
}

impl Done {
    fn add_no_copy(&mut self, paths: Vec<String>) {
        self.not_put_back
            .extend(paths.into_iter().map(|path| NotPutBack {
                path,
                why: WhyNotPutBack::NoCopy,
            }));
    }
}

impl From<GitError> for CantUndo {
    fn from(error: GitError) -> CantUndo {
        CantUndo::CantSave(CantSave::from(error))
    }
}

fn is_left_out(left_out: &[LeftOut], path: &Path) -> bool {
    left_out.iter().any(|one| path.starts_with(&one.path))
}

fn was_not_copied(at_the_base: Option<&FolderAtSave>, path: &Path) -> bool {
    at_the_base.is_some_and(|before| before.was_not_copied(path))
}

fn shown(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests;
