pub mod view;

pub use view::width_of_undo;

use std::path::{Path, PathBuf};

use gpui::{AnyElement, App, Context, FocusHandle, WeakEntity, Window};
use tako_protocol::agent::PermissionMode;
use tako_protocol::folder::{FolderRedoParams, FolderUndoParams, PutBack, YourChangesData};
use tako_protocol::session::{ArmState, SessionInfo};
use tako_protocol::{CallError, code};

use crate::labels;
use crate::labels::undo;
use crate::link_state::LinkState;
use crate::repo_card::RepoCard;
use crate::story_view::StoryView;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    pub folder: PathBuf,
    pub path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub asked: Asked,
    pub yours: YourChangesData,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Problem {
    folder: PathBuf,
    lines: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Yours<'a> {
    Ask,
    Keep,
    Lose(&'a str),
}

#[derive(Default)]
pub struct FolderUndo {
    runs: bool,
    question: Option<Question>,
    problem: Option<Problem>,
    focus: Option<FocusHandle>,
    needs_focus: bool,
    number: u64,
}

pub struct UndoControls<'a> {
    pub undo: &'a FolderUndo,
    pub can_undo: bool,
    pub repo_card: &'a RepoCard,
    pub view: WeakEntity<StoryView>,
}

impl FolderUndo {
    pub fn cant(&mut self, folder: PathBuf, why: String) {
        self.problem = Some(Problem {
            folder,
            lines: why.lines().map(str::to_string).collect(),
        });
    }

    fn starts(&mut self) -> u64 {
        self.runs = true;
        self.question = None;
        self.problem = None;
        self.number += 1;
        self.number
    }

    fn ends(&mut self, asked: Asked, ended: Result<PutBack, CallError>, cx: &mut App) {
        self.runs = false;
        let lines = match ended {
            Ok(done) => undo::not_put_back(&done),
            Err(CallError::Closed) => None,
            Err(error) => match yours_of(&error) {
                Some(yours) => {
                    self.question = Some(Question { asked, yours });
                    self.focus.get_or_insert_with(|| cx.focus_handle());
                    self.needs_focus = true;
                    return;
                }
                None => Some(vec![message(&error)]),
            },
        };
        self.problem = lines.map(|lines| Problem {
            folder: asked.folder,
            lines,
        });
    }
}

fn yours_of(error: &CallError) -> Option<YourChangesData> {
    let CallError::Rpc(error) = error else {
        return None;
    };
    let yours = (error.code == code::YOUR_CHANGES).then(|| error.data_as::<YourChangesData>());
    yours.flatten()
}

pub fn message(error: &CallError) -> String {
    match error {
        CallError::Rpc(error) => error.message.clone(),
        CallError::TimedOut(_) => labels::NO_ANSWER_IN_TIME.to_string(),
        other => other.to_string(),
    }
}

pub fn an_arm_can_write(info: &SessionInfo) -> bool {
    info.arms.iter().any(|arm| {
        let mode = arm.mode.as_ref().and_then(|mode| mode.mode);
        let writes = arm.in_turn && mode != Some(PermissionMode::ReadOnly);
        writes || arm.state == ArmState::Attached
    })
}

impl StoryView {
    pub fn undo_controls<'a>(&'a self, view: WeakEntity<StoryView>, cx: &App) -> UndoControls<'a> {
        let is_connected = self.connection().read(cx).state() == LinkState::Connected;
        let writes = self.info(cx).is_none_or(an_arm_can_write);
        UndoControls {
            undo: self.folder_undo(),
            repo_card: self.repo_card(),
            can_undo: is_connected && !writes && !self.folder_undo().runs,
            view,
        }
    }

    pub fn undo(&mut self, asked: Asked, cx: &mut Context<StoryView>) {
        self.send_undo(asked, Yours::Ask, cx);
    }

    pub fn keep_yours(&mut self, cx: &mut Context<StoryView>) {
        let question = self.folder_undo_mut().question.take();
        if let Some(Question { asked, .. }) = question
            && asked.path.is_none()
        {
            self.send_undo(asked, Yours::Keep, cx);
        }
        cx.notify();
    }

    pub fn lose_yours(&mut self, cx: &mut Context<StoryView>) {
        let question = self.folder_undo_mut().question.take();
        if let Some(Question { asked, yours }) = question {
            let answer = yours.revision.as_deref().map_or(Yours::Ask, Yours::Lose);
            self.send_undo(asked, answer, cx);
        }
    }

    pub fn close_undo_question(&mut self, cx: &mut Context<StoryView>) {
        self.folder_undo_mut().question = None;
        cx.notify();
    }

    pub fn close_undo_problem(&mut self, cx: &mut Context<StoryView>) {
        self.folder_undo_mut().problem = None;
        cx.notify();
    }

    fn send_undo(&mut self, asked: Asked, yours: Yours, cx: &mut Context<StoryView>) {
        let Some(session) = self.session().cloned() else {
            return;
        };
        let params = FolderUndoParams {
            session,
            folder: asked.folder.clone(),
            paths: asked.path.clone().map(|path| vec![path]),
            lose_yours: match yours {
                Yours::Lose(revision) => Some(revision.to_string()),
                Yours::Ask | Yours::Keep => None,
            },
            keep_yours: yours == Yours::Keep,
        };
        let number = self.folder_undo_mut().starts();
        let undoing = self
            .connection()
            .clone()
            .update(cx, |connection, cx| connection.undo_in_folder(params, cx));
        cx.spawn(async move |view, cx| {
            let ended = undoing.await;
            view.update(cx, |view, cx| view.undo_ends(number, asked, ended, cx))
                .ok();
        })
        .detach();
        cx.notify();
    }

    pub fn redo(&mut self, folder: &Path, cx: &mut Context<StoryView>) {
        let Some(session) = self.session().cloned() else {
            return;
        };
        let asked = Asked {
            folder: folder.to_path_buf(),
            path: None,
        };
        let params = FolderRedoParams {
            session,
            folder: folder.to_path_buf(),
        };
        let number = self.folder_undo_mut().starts();
        let redoing = self
            .connection()
            .clone()
            .update(cx, |connection, cx| connection.redo_in_folder(params, cx));
        cx.spawn(async move |view, cx| {
            let ended = redoing.await.map_err(as_a_problem);
            view.update(cx, |view, cx| view.undo_ends(number, asked, ended, cx))
                .ok();
        })
        .detach();
        cx.notify();
    }

    fn undo_ends(
        &mut self,
        number: u64,
        asked: Asked,
        ended: Result<PutBack, CallError>,
        cx: &mut Context<StoryView>,
    ) {
        if self.folder_undo().number == number {
            self.folder_undo_mut().ends(asked, ended, cx);
            cx.notify();
        }
    }

    pub fn focus_the_undo_question(&mut self, window: &mut Window, cx: &mut Context<StoryView>) {
        let undo = self.folder_undo_mut();
        if std::mem::take(&mut undo.needs_focus)
            && let Some(focus) = undo.focus.clone()
        {
            focus.focus(window, cx);
        }
    }

    pub fn forget_the_undo(&mut self) {
        let undo = self.folder_undo_mut();
        *undo = FolderUndo {
            number: undo.number + 1,
            ..FolderUndo::default()
        };
    }
}

fn as_a_problem(error: CallError) -> CallError {
    match error {
        CallError::Rpc(mut error) => {
            error.data = None;
            CallError::Rpc(error)
        }
        other => other,
    }
}

impl UndoControls<'_> {
    pub fn under_the_bar(&self, folder: &Path, cx: &App) -> Vec<AnyElement> {
        let question = self.undo.question.as_ref();
        let question = question.filter(|question| question.asked.folder == folder);
        let problem = self.undo.problem.as_ref();
        let problem = problem.filter(|problem| problem.folder == folder);
        let question = question.map(|question| self.card(question, cx));
        let problem = problem.map(|problem| self.problem_box(&problem.lines, cx));
        question.into_iter().chain(problem).collect()
    }
}
