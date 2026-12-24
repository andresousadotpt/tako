mod labels;
mod tree;
mod view;

use std::path::Path;
use std::time::Duration;

use gpui::{
    AppContext, AsyncApp, Context, FocusHandle, KeyDownEvent, ScrollStrategy, SharedString, Task,
    UniformListScrollHandle, WeakEntity, Window,
};
use tako_protocol::language_server::{
    CallDirection, CallId, CallsOf, FilePlace, LanguageServerCalls, LanguageServerCallsParams,
    LineSpan,
};
use tako_protocol::{CallError, code};

use self::tree::{CallPath, Level, Tree};
use super::asked::{AfterNoAnswer, AskedAt, after_no_answer};
use super::lookup::NoAnswer;
use super::places::place_at;
use super::reason::Reason;
use crate::editor::view::EditorView;

const WAIT_BEFORE_THE_LIST_SAYS_SO: Duration = Duration::from_millis(200);

#[derive(Default)]
pub struct Calls {
    asking: Option<Asking>,
    list: Option<CallList>,
}

#[derive(Clone)]
struct Question {
    asked: AskedAt,
    direction: CallDirection,
    function: Option<CallId>,
}

struct Asking {
    question: Question,
    _answer: Task<()>,
    _says_that_it_waits: Task<()>,
}

pub struct CallList {
    question: Question,
    content: Content,
    focus: FocusHandle,
    scroll: UniformListScrollHandle,
}

enum Content {
    Waiting,
    None,
    Failed(Failure),
    Found(Tree),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Failure {
    TheCodeChanged,
    NoAnswer { has_stopped: bool },
}

enum Answer {
    Found(LanguageServerCalls),
    TheCodeChanged,
    Failed,
    NotNow,
}

impl Question {
    fn of(&self) -> CallsOf {
        match self.function {
            Some(function) => CallsOf::Call(function),
            None => CallsOf::At(place_at(&self.asked.text, self.asked.offset)),
        }
    }
}

impl CallList {
    fn tree(&self) -> Option<&Tree> {
        match &self.content {
            Content::Found(tree) => Some(tree),
            Content::Waiting | Content::None | Content::Failed(_) => None,
        }
    }

    fn tree_mut(&mut self) -> Option<&mut Tree> {
        match &mut self.content {
            Content::Found(tree) => Some(tree),
            Content::Waiting | Content::None | Content::Failed(_) => None,
        }
    }

    fn show_the_picked_row(&self) {
        if let Some(tree) = self.tree() {
            let row = tree.picked_row();
            self.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
        }
    }
}

fn is_gone(error: &CallError) -> bool {
    matches!(error, CallError::Rpc(error) if error.code == code::NOT_FOUND)
}

async fn answer(
    view: &WeakEntity<EditorView>,
    asked: &AskedAt,
    of: CallsOf,
    direction: CallDirection,
    cx: &mut AsyncApp,
) -> Answer {
    loop {
        let asking = view.update(cx, |view, cx| {
            let path = asked.file.path.clone();
            view.ask_or_say_why(
                &asked.file.path,
                move |version, connection, cx| {
                    let params = LanguageServerCallsParams {
                        path,
                        version,
                        of,
                        direction,
                    };
                    connection.find_calls(params, cx)
                },
                cx,
            )
        });
        let Ok(Some(asking)) = asking else {
            return Answer::NotNow;
        };
        match asking.await {
            Ok((version, found)) if found.version == version => return Answer::Found(found),
            Ok(_) => return Answer::Failed,
            Err(NoAnswer::TheTextChanged) if matches!(of, CallsOf::Call(_)) => continue,
            Err(NoAnswer::TheTextChanged) => return Answer::NotNow,
            Err(NoAnswer::Failed(error)) if is_gone(&error) => return Answer::TheCodeChanged,
            Err(NoAnswer::Failed(_)) => {}
        }
        match after_no_answer(view, asked, EditorView::say_that_the_calls_wait, cx).await {
            AfterNoAnswer::AskAgain => {}
            AfterNoAnswer::Failed => return Answer::Failed,
            AfterNoAnswer::NotNow => return Answer::NotNow,
        }
    }
}

impl EditorView {
    pub(in crate::editor) fn show_the_calls(
        &mut self,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        let offset = self.under_the_mouse_or_at_the_caret(cx);
        self.put_the_caret_at(offset, window, cx);
        self.language.reason = None;
        self.language.asking = None;
        self.close_a_waiting_list(cx);
        if let Some(asked) = self.asked_at(offset, cx) {
            let question = Question {
                asked,
                direction: CallDirection::Callers,
                function: None,
            };
            self.ask_for_calls(question, window, cx);
        }
    }

    fn ask_for_calls(&mut self, question: Question, window: &Window, cx: &mut Context<EditorView>) {
        let folders = self.folders(&question.asked.file.session, cx);
        let through = match question.function {
            Some(_) => self.a_text_to_ask_through(&question.asked),
            None => question.asked.clone(),
        };
        let asked = question.clone();
        let answer = cx.spawn_in(window, async move |view, cx| {
            let answer = answer(&view, &through, asked.of(), asked.direction, cx).await;
            let (functions, total, function) = match answer {
                Answer::Found(found) => (found.calls, found.total, found.function),
                Answer::TheCodeChanged | Answer::Failed | Answer::NotNow => {
                    view.update_in(cx, |view, window, cx| {
                        view.no_calls_came(asked, &answer, window, cx);
                    })
                    .ok();
                    return;
                }
            };
            let calls = async move { tree::Calls::new(functions, total, &folders) };
            let calls = cx.background_spawn(calls).await;
            view.update_in(cx, |view, window, cx| {
                view.language.calls.asking = None;
                match function {
                    Some(function) => {
                        let question = Question {
                            function: Some(function),
                            ..asked
                        };
                        view.calls_came(question, calls, window, cx);
                    }
                    None => view.say_it_isnt_a_function(&asked.asked, cx),
                }
            })
            .ok();
        });
        let says_that_it_waits = cx.spawn(async move |view, cx| {
            cx.background_executor()
                .timer(WAIT_BEFORE_THE_LIST_SAYS_SO)
                .await;
            view.update(cx, |view, cx| view.say_that_the_calls_wait(cx))
                .ok();
        });
        self.language.calls.asking = Some(Asking {
            question,
            _answer: answer,
            _says_that_it_waits: says_that_it_waits,
        });
    }

    fn a_text_to_ask_through(&self, asked: &AskedAt) -> AskedAt {
        let mut through = asked.clone();
        let is_open = self.language.links.contains_key(&asked.file.path);
        if let Some(shown) = self.shown_file().filter(|_| !is_open) {
            through.file = shown.key.clone();
        }
        through
    }

    fn no_calls_came(
        &mut self,
        question: Question,
        answer: &Answer,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        self.language.calls.asking = None;
        let failure = match answer {
            Answer::TheCodeChanged => Failure::TheCodeChanged,
            Answer::Failed => Failure::NoAnswer {
                has_stopped: self.has_stopped(&question.asked, cx),
            },
            Answer::Found(_) | Answer::NotNow => return self.close_waiting_calls(cx),
        };
        self.fill_the_calls(question, Content::Failed(failure), window, cx);
    }

    fn calls_came(
        &mut self,
        question: Question,
        calls: tree::Calls,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        let content = if calls.calls.is_empty() {
            Content::None
        } else {
            Content::Found(Tree::new(calls, question.direction))
        };
        self.fill_the_calls(question, content, window, cx);
    }

    fn say_it_isnt_a_function(&mut self, asked: &AskedAt, cx: &mut Context<EditorView>) {
        self.close_waiting_calls(cx);
        if !self.still_asks(asked, cx) {
            return;
        }
        let reason = if asked.name.is_empty() {
            Reason::under_the_word(labels::NO_FUNCTION_HERE)
        } else {
            Reason::under_the_word(labels::isnt_a_function(&asked.name))
                .because(Some(labels::FIND_USES_SHOWS_THEM.to_string()))
        };
        self.show_the_reason(reason, asked.word_start(), cx);
    }

    fn say_that_the_calls_wait(&mut self, cx: &mut Context<EditorView>) {
        let Some(asking) = &self.language.calls.asking else {
            return;
        };
        let question = asking.question.clone();
        self.show_call_list(question, Content::Waiting, cx);
    }

    fn fill_the_calls(
        &mut self,
        question: Question,
        content: Content,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        let is_still_there = self.still_asks(&question.asked, cx);
        if is_still_there || self.waits_for_calls() {
            self.show_call_list(question, content, cx);
        }
        let list = self.shown_calls().filter(|list| list.tree().is_some());
        if let Some(focus) = list.map(|list| list.focus.clone())
            && is_still_there
        {
            self.focus_and_show_the_caret(focus, window, cx);
        }
    }

    fn show_call_list(
        &mut self,
        question: Question,
        content: Content,
        cx: &mut Context<EditorView>,
    ) {
        self.unlight_the_name(cx);
        self.forget_the_problem_list();
        self.language.list = None;
        let shown = self.language.calls.list.take();
        let focus = shown.map_or_else(|| cx.focus_handle(), |list| list.focus);
        self.language.calls.list = Some(CallList {
            question,
            content,
            focus,
            scroll: UniformListScrollHandle::new(),
        });
        cx.notify();
    }

    fn waits_for_calls(&self) -> bool {
        let list = self.language.calls.list.as_ref();
        list.is_some_and(|list| matches!(list.content, Content::Waiting))
    }

    fn close_waiting_calls(&mut self, cx: &mut Context<EditorView>) {
        if self.waits_for_calls() {
            self.language.calls.list = None;
            cx.notify();
        }
    }

    pub(super) fn stop_asking_for_calls(&mut self) {
        self.language.calls.asking = None;
        if self.waits_for_calls() {
            self.language.calls.list = None;
        }
    }

    pub(in crate::editor) fn forget_the_calls(&mut self) {
        self.language.calls = Calls::default();
    }

    pub(super) fn close_the_calls(&mut self, window: &mut Window, cx: &mut Context<EditorView>) {
        self.forget_the_calls();
        self.unlight_the_name(cx);
        self.focus_the_text(window, cx);
        cx.notify();
    }

    pub(super) fn end_the_calls_you_asked_in(&mut self, path: &Path) {
        let calls = &mut self.language.calls;
        let is_in_it = |question: &Question| question.asked.file.path == path;
        if matches!(&calls.asking, Some(asking) if is_in_it(&asking.question)) {
            calls.asking = None;
        }
        let list = calls.list.as_ref();
        if list.is_some_and(|list| list.tree().is_none() && is_in_it(&list.question)) {
            calls.list = None;
        }
    }

    pub(super) fn shown_calls(&self) -> Option<&CallList> {
        let list = self.language.calls.list.as_ref()?;
        self.is_in_session(&list.question.asked.file.session)
            .then_some(list)
    }

    fn call_tree_mut(&mut self) -> Option<&mut Tree> {
        self.language.calls.list.as_mut()?.tree_mut()
    }

    fn switch_the_calls(
        &mut self,
        direction: CallDirection,
        window: &Window,
        cx: &mut Context<EditorView>,
    ) {
        let Some(list) = self.shown_calls() else {
            return;
        };
        if list.question.direction == direction {
            return;
        }
        let question = Question {
            direction,
            ..list.question.clone()
        };
        self.show_call_list(question.clone(), Content::Waiting, cx);
        self.ask_for_calls(question, window, cx);
    }

    fn ask_for_the_calls_again(&mut self, window: &mut Window, cx: &mut Context<EditorView>) {
        let Some(question) = self.shown_calls().map(|list| list.question.clone()) else {
            return;
        };
        let starting = self.start_a_failed_server(&question.asked, cx);
        cx.spawn_in(window, async move |view, cx| {
            if let Some(starting) = starting {
                starting.await;
            }
            view.update_in(cx, |view, window, cx| {
                view.ask_for_calls(question, window, cx);
            })
            .ok();
        })
        .detach();
    }

    fn key_pressed_in_the_calls(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        let Some(tree) = self.call_tree_mut() else {
            return;
        };
        let picked = tree.picked().clone();
        let is_open = tree.call(&picked).and_then(|call| call.level.is_open());
        match event.keystroke.key.as_str() {
            "up" => tree.move_by_one(-1),
            "down" => tree.move_by_one(1),
            "right" if is_open == Some(true) => tree.step_in(),
            "right" => self.open_a_level(&picked, cx),
            "left" if is_open == Some(true) => tree.close(&picked),
            "left" => tree.step_out(),
            "enter" => self.open_a_call(&picked, window, cx),
            _ => return,
        }
        if let Some(list) = self.shown_calls() {
            list.show_the_picked_row();
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn open_or_close_a_level(&mut self, path: &CallPath, cx: &mut Context<EditorView>) {
        let Some(tree) = self.call_tree_mut() else {
            return;
        };
        let is_open = tree.call(path).and_then(|call| call.level.is_open());
        if is_open == Some(true) {
            tree.close(path);
            cx.notify();
        } else {
            self.open_a_level(path, cx);
        }
    }

    fn open_a_level(&mut self, path: &CallPath, cx: &mut Context<EditorView>) {
        let Some(tree) = self.call_tree_mut() else {
            return;
        };
        let Some(call) = tree.call(path) else {
            return;
        };
        if call.level.needs_an_answer() {
            let id = call.function.id;
            let loading = self.load_a_level(path.clone(), id, cx);
            if let Some((tree, loading)) = self.call_tree_mut().zip(loading) {
                tree.set_level(path, Level::Loading { _answer: loading });
            }
        } else {
            tree.open(path);
        }
        cx.notify();
    }

    fn load_a_level(
        &self,
        path: CallPath,
        id: CallId,
        cx: &mut Context<EditorView>,
    ) -> Option<Task<()>> {
        let question = &self.shown_calls()?.question;
        let direction = question.direction;
        let asked = self.a_text_to_ask_through(&question.asked);
        let folders = self.folders(&question.asked.file.session, cx);
        Some(cx.spawn(async move |view, cx| {
            let failed = |why| Level::Failed(SharedString::from(why));
            let level = match answer(&view, &asked, CallsOf::Call(id), direction, cx).await {
                Answer::Found(found) => {
                    let calls = async move {
                        let calls = tree::Calls::new(found.calls, found.total, &folders);
                        Level::loaded(calls)
                    };
                    cx.background_spawn(calls).await
                }
                Answer::TheCodeChanged => failed(labels::THE_CODE_CHANGED),
                Answer::Failed | Answer::NotNow => failed(labels::NO_ANSWER),
            };
            view.update(cx, |view, cx| {
                if let Some(tree) = view.call_tree_mut() {
                    tree.set_level(&path, level);
                }
                cx.notify();
            })
            .ok();
        }))
    }

    fn open_a_call(&mut self, path: &CallPath, window: &mut Window, cx: &mut Context<EditorView>) {
        let Some(tree) = self.call_tree_mut() else {
            return;
        };
        tree.pick(path);
        if let Some(call) = tree.call(path) {
            let at = call.function.at;
            let place = FilePlace {
                path: call.function.path.clone(),
                at: at.start,
                text: String::new(),
                name: LineSpan {
                    start: at.start.column,
                    end: at.end.column,
                },
            };
            self.open_and_light_place(&place, window, cx);
        }
        cx.notify();
    }

    fn ask_an_agent_about_the_calls(&self, cx: &mut Context<EditorView>) {
        let Some(list) = self.shown_calls() else {
            return;
        };
        let why = match list.content {
            Content::Failed(failure) => self.why_no_calls(list, failure, cx),
            Content::Waiting | Content::None | Content::Found(_) => None,
        };
        let what_failed = labels::cant_find(list.question.direction);
        self.ask_an_agent_why(&list.question.asked, what_failed, why, cx);
    }
}

#[cfg(test)]
mod tests;
