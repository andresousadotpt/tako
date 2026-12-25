use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::{App, Context};
use tako_protocol::language_server::{Language, LanguageServer, LanguageServerProblems, Problem};
use tako_protocol::types::SessionId;

use super::rows::{ProblemCount, ProblemRows};
use crate::editor::folders::{RealFolders, SessionFolders};
use crate::editor::view::EditorView;
use tako_protocol::repo_or_folder::RepoOrFolder;

#[derive(Default)]
pub struct Known {
    by_file: BTreeMap<PathBuf, Rc<[Problem]>>,
    changes: u64,
}

#[derive(Default)]
pub struct RowsFor {
    changes: u64,
    pub(super) session: Option<SessionId>,
    folders: SessionFolders,
    real_folders: RealFolders,
    open: Vec<PathBuf>,
    has_the_whole_repo: bool,
}

impl Known {
    fn learn(&mut self, file: &Path, problems: &[Problem]) {
        self.changes += 1;
        if problems.is_empty() {
            self.by_file.remove(file);
        } else {
            self.by_file.insert(file.to_path_buf(), problems.into());
        }
    }

    fn forget(&mut self, file: &Path) {
        self.keep(|known| known != file);
    }

    fn keep(&mut self, is_kept: impl Fn(&Path) -> bool) {
        let before = self.by_file.len();
        self.by_file.retain(|file, _| is_kept(file));
        self.changes += u64::from(self.by_file.len() != before);
    }

    fn of(&self, file: &Path) -> Option<Rc<[Problem]>> {
        self.by_file.get(file).cloned()
    }
}

impl RowsFor {
    fn is_same_as(&self, other: &RowsFor) -> bool {
        self.changes == other.changes
            && self.session == other.session
            && self.folders == other.folders
            && self.open == other.open
            && self.has_the_whole_repo == other.has_the_whole_repo
    }
}

fn checks_the_whole_repo(server: &LanguageServer) -> bool {
    server.language == Language::Rust && server.repo_code
}

impl EditorView {
    pub(in crate::editor::language_server) fn found_problems(
        &mut self,
        found: &LanguageServerProblems,
        cx: &mut Context<EditorView>,
    ) {
        let is_of_this_text = found
            .version
            .is_none_or(|version| self.sent_version_of(&found.path) == Some(version));
        if !is_of_this_text && !found.problems.is_empty() {
            return;
        }
        let problems = &mut self.language.problems;
        problems.known.learn(&found.path, &found.problems);
        self.underline(&found.path, &found.problems, cx);
        cx.notify();
    }

    pub(in crate::editor::language_server) fn underline_what_is_known(
        &self,
        file: &Path,
        cx: &mut Context<EditorView>,
    ) {
        if let Some(problems) = self.language.problems.known.of(file) {
            self.underline(file, &problems, cx);
        }
    }

    pub(in crate::editor::language_server) fn forget_the_problems_of(
        &mut self,
        file: &Path,
        cx: &App,
    ) {
        let server = self.server_of(file, cx);
        if !server.is_some_and(checks_the_whole_repo) {
            self.language.problems.known.forget(file);
        }
    }

    pub(in crate::editor::language_server) fn keep_only_problems_of_open_texts(&mut self) {
        let links = &self.language.links;
        let is_open = |file: &Path| links.get(file).is_some_and(|link| link.has_an_owner());
        self.language.problems.known.keep(is_open);
    }

    fn has_the_problems_of_the_whole_repo(&self, open: &[PathBuf], cx: &App) -> bool {
        let mut servers = open.iter().filter_map(|file| self.server_of(file, cx));
        servers.any(checks_the_whole_repo)
    }

    fn rows_wanted_now(&self, cx: &App) -> Option<RowsFor> {
        let session = self.session()?.clone();
        let files = self.files.of_session(&session);
        let mut open: Vec<PathBuf> = files.map(|file| file.key.path.clone()).collect();
        open.sort_unstable();
        Some(RowsFor {
            changes: self.language.problems.known.changes,
            folders: self.folders(&session, cx),
            real_folders: RealFolders::default(),
            has_the_whole_repo: self.has_the_problems_of_the_whole_repo(&open, cx),
            open,
            session: Some(session),
        })
    }

    pub(in crate::editor) fn refresh_the_problems(&mut self, cx: &App) {
        let mut wanted = self.rows_wanted_now(cx).unwrap_or_default();
        let problems = &mut self.language.problems;
        let shown = &mut problems.rows_for;
        if wanted.is_same_as(shown) {
            return;
        }
        wanted.real_folders = if wanted.folders == shown.folders {
            std::mem::take(&mut shown.real_folders)
        } else {
            wanted.folders.real()
        };
        let known = problems.known.by_file.iter().filter_map(|(file, found)| {
            let place = wanted.real_folders.place_of(file);
            let is_open = wanted.open.binary_search(file).is_ok();
            let is_shown = is_open || (wanted.has_the_whole_repo && place.is_some());
            is_shown.then(|| (file.clone(), place, Rc::clone(found)))
        });
        problems.rows = ProblemRows::new(known);
        problems.rows_for = wanted;
        problems.follow_the_new_rows();
    }

    pub(in crate::editor::language_server) fn problem_count(&self) -> ProblemCount {
        self.language.problems.rows.count()
    }

    pub(in crate::editor::language_server) fn lists_all_of(&self) -> Option<RepoOrFolder> {
        let has_everything = self.language.problems.rows_for.has_the_whole_repo;
        has_everything.then(|| self.shown_repo_or_folder())
    }

    pub(in crate::editor) fn lists_problems(&self, cx: &App) -> bool {
        self.a_server_answers(cx) || self.problem_count().all > 0
    }
}
