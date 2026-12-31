mod card;
mod clock;
#[cfg(test)]
pub(super) mod preview_steps;
mod results;
mod view;

use std::collections::HashMap;
use std::path::Path;
use std::time::Instant;

use gpui::{
    App, AppContext, Context, Entity, FocusHandle, ScrollHandle, Subscription, Task, Window,
};
use gpui_component::input::{EditorState, InputEvent};
use tako_protocol::CallError;
use tako_protocol::practice::{
    Asks, ItemRef, ItemSource, PracticeAnswerParams, PracticeAnswerResult, PracticeItem,
    PracticeOpenDrillParams, PracticeOpenDrillResult, PracticeReply, Recall, RightAnswer, ShownGap,
    Tried, Verdict,
};

use self::clock::Clock;
use super::{Answered, Card, LONGEST_ANSWER, PracticePage, Stage, couldnt};
use crate::editor::languages;

const LINES_ABOVE_THE_BODY: usize = 6;

#[derive(Default)]
pub(super) struct Drills {
    started: HashMap<ItemRef, Drill>,
    open: Option<ItemRef>,
    ticking: Option<Task<()>>,
}

struct Drill {
    item: PracticeItem,
    around: PracticeOpenDrillResult,
    yours: Entity<EditorState>,
    says: Option<Entity<EditorState>>,
    clock: Clock,
    step: Step,
    trouble: Option<String>,
    focus: FocusHandle,
    scroll: ScrollHandle,
    _events: Subscription,
}

enum Step {
    Write,
    RunTheTest,
    LookAtTheCode,
    Failed { output: String },
    Compare(Box<Answered>),
    Rate(Box<Answered>),
    Done(Box<Answered>),
}

impl Drills {
    pub(super) fn has(&self, item: &PracticeItem) -> bool {
        self.started.contains_key(&item.item)
    }

    pub(super) fn forget_the_changed(&mut self, ready: &[PracticeItem]) {
        let has_changed = |drill: &Drill| {
            let same = ready.iter().find(|item| item.item == drill.item.item);
            same.is_some_and(|item| *item != drill.item)
        };
        self.started
            .retain(|_, drill| !matches!(drill.step, Step::Write) || !has_changed(drill));
        let is_there = |item: &ItemRef| self.started.contains_key(item);
        self.open = self.open.take().filter(is_there);
    }

    fn open(&self) -> Option<&Drill> {
        self.started.get(self.open.as_ref()?)
    }
}

impl Step {
    fn takes_your_code(&self) -> bool {
        matches!(self, Step::Write | Step::Failed { .. })
    }

    fn answered(&self) -> Option<&Answered> {
        match self {
            Step::Compare(answered) | Step::Rate(answered) | Step::Done(answered) => Some(answered),
            _ => None,
        }
    }
}

impl Drill {
    fn new(
        item: PracticeItem,
        around: PracticeOpenDrillResult,
        window: &mut Window,
        cx: &mut Context<PracticePage>,
    ) -> Drill {
        let whole = [around.above.join("\n"), around.below.join("\n")].concat();
        let yours = code_field(&item, &whole, around.indent.clone(), window, cx);
        let name = item.item.clone();
        let events = cx.subscribe_in(&yours, window, move |page, _, event, window, cx| {
            match event {
                InputEvent::Change => page.you_typed(&name, window, cx),
                InputEvent::PressEnter {
                    secondary: true, ..
                } => page.run_the_test(&name, window, cx),
                _ => {}
            }
            cx.notify();
        });
        let scroll = ScrollHandle::new();
        scroll.scroll_to_top_of_item(around.above.len().saturating_sub(LINES_ABOVE_THE_BODY));
        Drill {
            item,
            around,
            yours,
            says: None,
            clock: Clock::default(),
            step: Step::Write,
            trouble: None,
            focus: cx.focus_handle(),
            scroll,
            _events: events,
        }
    }

    fn command(&self) -> Option<&str> {
        match &self.item.asks {
            Asks::Drill { command } => command.as_deref(),
            _ => None,
        }
    }

    fn reply(&self, now: Instant, cx: &App) -> Option<PracticeReply> {
        let text = self.yours.read(cx).value().to_string();
        let code = self.item.code.clone()?;
        (!text.trim().is_empty()).then(|| PracticeReply::Drill {
            text,
            is_late: self.clock.is_over(now),
            shown: ShownGap {
                code,
                command: self.command().map(str::to_string),
            },
        })
    }

    fn show_what_the_code_says(&mut self, window: &mut Window, cx: &mut Context<PracticePage>) {
        let result = self.step.answered().map(|answered| &answered.result);
        let Some(RightAnswer::Body { text }) = result.and_then(|result| result.right.as_ref())
        else {
            return;
        };
        let text = without_the_shared_indent(text);
        self.says = Some(code_field(&self.item, &text, text.clone(), window, cx));
    }
}

fn code_field(
    item: &PracticeItem,
    whole: &str,
    text: String,
    window: &mut Window,
    cx: &mut Context<PracticePage>,
) -> Entity<EditorState> {
    let path = match &item.source {
        ItemSource::Lines { path, .. } => path.as_str(),
        _ => "",
    };
    let language = languages::language_of(Path::new(path));
    cx.new(|cx| {
        EditorState::new(window, cx)
            .language(language.grammar)
            .tab_size(languages::indent_of(whole, language))
            .line_number(false)
            .soft_wrap(false)
            .folding(false)
            .indent_guides(false)
            .match_brackets(false)
            .scroll_beyond_last_line(Some(0))
            .default_value(text)
    })
}

fn without_the_shared_indent(text: &str) -> String {
    let indent = |line: &str| line.len() - line.trim_start_matches([' ', '\t']).len();
    let with_text = text.lines().filter(|line| !line.trim().is_empty());
    let shared = with_text.map(indent).min().unwrap_or_default();
    let lines = text.lines().map(|line| line.get(shared..).unwrap_or(""));
    lines.collect::<Vec<&str>>().join("\n")
}

impl PracticePage {
    fn drill(&mut self, item: &ItemRef) -> Option<&mut Drill> {
        self.drills.started.get_mut(item)
    }

    pub(super) fn open_the_editor(
        &mut self,
        item: &ItemRef,
        window: &mut Window,
        cx: &mut Context<PracticePage>,
    ) {
        self.close_popovers(cx);
        if self.drills.started.contains_key(item) {
            return self.go_on(item, window, cx);
        }
        let Some(open) = self.card(item).and_then(Card::open) else {
            return;
        };
        if std::mem::replace(&mut open.is_sending, true) {
            return;
        }
        open.trouble = None;
        let params = PracticeOpenDrillParams { item: item.clone() };
        let opening = self
            .connection
            .update(cx, |connection, cx| connection.open_drill(params, cx));
        let item = item.clone();
        cx.spawn_in(window, async move |page, cx| {
            let opened = opening.await;
            page.update_in(cx, |page, window, cx| {
                page.opened(&item, opened, window, cx)
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn opened(
        &mut self,
        item: &ItemRef,
        opened: Result<PracticeOpenDrillResult, CallError>,
        window: &mut Window,
        cx: &mut Context<PracticePage>,
    ) {
        cx.notify();
        let Some(card) = self.card(item) else { return };
        let shown = card.item.clone();
        let Some(open) = card.open() else { return };
        open.is_sending = false;
        match opened {
            Ok(around) => {
                let drill = Drill::new(shown, around, window, cx);
                self.drills.started.insert(item.clone(), drill);
                self.go_on(item, window, cx);
            }
            Err(error) => {
                open.trouble = Some(crate::labels::practice::cant_open_the_drill(
                    &error.to_string(),
                ));
                self.read_again(cx);
            }
        }
    }

    fn go_on(&mut self, item: &ItemRef, window: &mut Window, cx: &mut Context<PracticePage>) {
        let now = cx.background_executor().now();
        let Some(drill) = self.drill(item) else {
            return;
        };
        if matches!(drill.step, Step::Write) {
            drill.clock.go(now);
        }
        if drill.step.takes_your_code() {
            let end = drill.yours.read(cx).value().len();
            drill.yours.update(cx, |yours, cx| {
                yours.set_selected_range(end..end, cx);
                yours.focus(window, cx);
            });
        } else {
            drill.focus.focus(window, cx);
        }
        self.drills.open = Some(item.clone());
        self.tick(window, cx);
        cx.notify();
    }

    pub(super) fn leave_the_editor(&mut self, window: &mut Window, cx: &mut Context<PracticePage>) {
        let Some(item) = self.drills.open.clone() else {
            return;
        };
        self.stop_the_open_clock(cx);
        self.drills.open = None;
        if let Some(card) = self.card(&item) {
            card.focus.clone().focus(window, cx);
        }
        cx.notify();
    }

    pub(super) fn close_the_drills(&mut self, cx: &mut Context<PracticePage>) {
        self.stop_the_open_clock(cx);
        self.drills.open = None;
        self.drills
            .started
            .retain(|_, drill| !matches!(drill.step, Step::Done(_)));
    }

    fn stop_the_open_clock(&mut self, cx: &mut Context<PracticePage>) {
        let now = cx.background_executor().now();
        self.drills.ticking = None;
        if let Some(drill) = self.drills.open.clone().and_then(|item| self.drill(&item)) {
            drill.clock.wait(now);
        }
    }

    fn tick(&mut self, window: &mut Window, cx: &mut Context<PracticePage>) {
        let next = |page: &PracticePage, cx: &App| {
            let clock = page.drills.open()?.clock;
            clock.next_tick(cx.background_executor().now())
        };
        self.drills.ticking = Some(cx.spawn_in(window, async move |page, cx| {
            while let Ok(Some(until)) = page.read_with(cx, next) {
                cx.background_executor().timer(until).await;
                if page.update(cx, |_, cx| cx.notify()).is_err() {
                    return;
                }
            }
        }));
    }

    fn you_typed(&mut self, item: &ItemRef, window: &mut Window, cx: &mut Context<PracticePage>) {
        let now = cx.background_executor().now();
        let is_open = self.drills.open.as_ref() == Some(item);
        let failed = self
            .drill(item)
            .filter(|drill| is_open && matches!(drill.step, Step::Failed { .. }));
        if let Some(drill) = failed {
            drill.step = Step::Write;
            drill.clock.go(now);
            self.tick(window, cx);
        }
    }

    fn run_the_test(
        &mut self,
        item: &ItemRef,
        window: &mut Window,
        cx: &mut Context<PracticePage>,
    ) {
        let now = cx.background_executor().now();
        let Some(drill) = self.drills.started.get(item) else {
            return;
        };
        let reply = drill.reply(now, cx);
        if let Some(reply) = reply.filter(|_| matches!(drill.step, Step::Write)) {
            self.send_the_drill(item, reply, Step::RunTheTest, window, cx);
        }
    }

    fn show_the_code(
        &mut self,
        item: &ItemRef,
        window: &mut Window,
        cx: &mut Context<PracticePage>,
    ) {
        let drill = self.drills.started.get(item);
        if drill.is_some_and(|drill| drill.step.takes_your_code()) {
            self.send_the_drill(
                item,
                PracticeReply::ShowCode,
                Step::LookAtTheCode,
                window,
                cx,
            );
        }
    }

    pub(super) fn rate_the_drill(
        &mut self,
        item: &ItemRef,
        recall: Recall,
        window: &mut Window,
        cx: &mut Context<PracticePage>,
    ) {
        let drill = self.drills.started.get(item);
        let compared = drill.and_then(|drill| match &drill.step {
            Step::Compare(answered) => Some(answered.clone()),
            _ => None,
        });
        if let Some(compared) = compared {
            let reply = PracticeReply::Rated { recall };
            self.send_the_drill(item, reply, Step::Rate(compared), window, cx);
        }
    }

    fn send_the_drill(
        &mut self,
        item: &ItemRef,
        reply: PracticeReply,
        meanwhile: Step,
        window: &mut Window,
        cx: &mut Context<PracticePage>,
    ) {
        let now = cx.background_executor().now();
        let Some(drill) = self.drill(item) else {
            return;
        };
        drill.clock.wait(now);
        drill.trouble = None;
        let before = std::mem::replace(&mut drill.step, meanwhile);
        let seconds = drill.clock.spent(now).as_secs().min(LONGEST_ANSWER);
        drill.focus.focus(window, cx);
        let params = PracticeAnswerParams {
            item: item.clone(),
            reply: reply.clone(),
            seconds: u32::try_from(seconds).unwrap_or_default(),
            flash_round: None,
        };
        let answering = self
            .connection
            .update(cx, |connection, cx| connection.answer_practice(params, cx));
        let item = item.clone();
        cx.spawn_in(window, async move |page, cx| {
            let answered = answering.await;
            page.update_in(cx, |page, window, cx| match answered {
                Ok(result) => page.drill_was_answered(&item, reply, result, window, cx),
                Err(error) => page.drill_has_trouble(&item, before, &error, window, cx),
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn drill_has_trouble(
        &mut self,
        item: &ItemRef,
        before: Step,
        error: &CallError,
        window: &mut Window,
        cx: &mut Context<PracticePage>,
    ) {
        if let Some(drill) = self.drill(item) {
            drill.step = before;
            drill.trouble = Some(couldnt(error));
        }
        if self.drills.open.as_ref() == Some(item) {
            self.go_on(item, window, cx);
        }
        self.read_again(cx);
        cx.notify();
    }

    fn drill_was_answered(
        &mut self,
        item: &ItemRef,
        reply: PracticeReply,
        result: PracticeAnswerResult,
        window: &mut Window,
        cx: &mut Context<PracticePage>,
    ) {
        cx.notify();
        let is_open = self.drills.open.as_ref() == Some(item);
        let Some(drill) = self.drill(item) else {
            return;
        };
        match (&result.verdict, &result.tried) {
            (Verdict::TryAgain, Some(Tried::Failed { output, .. })) => {
                drill.step = Step::Failed {
                    output: output.clone(),
                };
                if is_open {
                    self.go_on(item, window, cx);
                }
                return;
            }
            (Verdict::RateYourself { .. }, _) => {
                drill.step = Step::Compare(Box::new(Answered { reply, result }));
                return drill.show_what_the_code_says(window, cx);
            }
            _ => {}
        }
        let answered = match drill.step.answered().cloned() {
            Some(compared) => compared.then_rated(result),
            None => Answered { reply, result },
        };
        drill.step = Step::Done(Box::new(answered.clone()));
        drill.show_what_the_code_says(window, cx);
        if let Some(card) = self.card(item) {
            card.stage = Stage::Done(Box::new(answered));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_code_starts_at_the_left_and_keeps_its_shape() {
        let text = "    if (a) {\n      b()\n\n    }";
        assert_eq!(without_the_shared_indent(text), "if (a) {\n  b()\n\n}");
        assert_eq!(without_the_shared_indent("\ta()\n\t\tb()"), "a()\n\tb()");
    }
}
