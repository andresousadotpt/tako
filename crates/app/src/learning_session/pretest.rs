use std::time::Duration;

use gpui::{
    AnyElement, App, Context, Div, Entity, EventEmitter, FocusHandle, InteractiveElement,
    IntoElement, KeyBinding, ParentElement, Render, StatefulInteractiveElement, Styled, Task,
    Window, actions, div, px,
};
use gpui_component::Icon;
use gpui_kit_assets::IconName;
use tako_protocol::learning_session::{
    Pretest, PretestAnswer, PretestReply, ShownAt, TaskPretestParams, YouSaid,
};
use tako_protocol::task::{Confidence, Task as TakoTask, TaskId};
use tako_protocol::types::SessionId;
use tako_terminal::visible;

use crate::connection::Connection;
use crate::editor::view::OpenInEditor;
use crate::labels;
use crate::labels::learning_session as texts;
use crate::parts::button::{ButtonKind, NamedButton, button, text_button};
use crate::parts::how_sure::levels;
use crate::parts::numbered_choice::{Look, numbered_choice};
use crate::parts::question_card::{question_card_on_its_own, question_title, question_trouble};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const KEY_CONTEXT: &str = "PretestCard";
const TICK: Duration = Duration::from_secs(1);

actions!(
    pretest,
    [PickFirst, PickSecond, PickThird, PickFourth, SkipTheRest]
);

pub fn bind_keys(cx: &mut App) {
    let on_the_card = Some(KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("1", PickFirst, on_the_card),
        KeyBinding::new("2", PickSecond, on_the_card),
        KeyBinding::new("3", PickThird, on_the_card),
        KeyBinding::new("4", PickFourth, on_the_card),
        KeyBinding::new("escape", SkipTheRest, on_the_card),
    ]);
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Place {
    task: TaskId,
    question: Option<usize>,
}

struct Asked {
    place: Place,
    choice: Option<usize>,
    seconds_open: u32,
    is_sending: bool,
    trouble: Option<String>,
}

pub struct PretestCard {
    connection: Entity<Connection>,
    session: Option<SessionId>,
    asked: Option<Asked>,
    clock: Option<Task<()>>,
    was_drawn: bool,
    focus: FocusHandle,
    go_on: FocusHandle,
}

impl EventEmitter<OpenInEditor> for PretestCard {}

impl PretestCard {
    pub fn new(connection: Entity<Connection>, cx: &mut Context<PretestCard>) -> PretestCard {
        let stop = |cx: &mut Context<PretestCard>| cx.focus_handle().tab_index(0).tab_stop(true);
        PretestCard {
            connection,
            session: None,
            asked: None,
            clock: None,
            was_drawn: false,
            focus: stop(cx),
            go_on: stop(cx),
        }
    }

    pub fn show(&mut self, session: Option<SessionId>, cx: &mut Context<PretestCard>) {
        if self.session != session {
            self.session = session;
            self.asked = None;
            self.clock = None;
            cx.notify();
        }
    }

    pub fn follow(
        &mut self,
        window: &mut Window,
        cx: &mut Context<PretestCard>,
    ) -> Option<FocusHandle> {
        let place = self.task(cx).and_then(|task| {
            let question = match task.pretest()? {
                Pretest::Asks { question, .. } => Some(*question),
                Pretest::Shows { .. } => None,
                Pretest::Coming | Pretest::NotReady => return None,
            };
            Some(Place {
                task: task.task.clone(),
                question,
            })
        });
        let Some(place) = place else {
            self.asked = None;
            self.clock = None;
            return None;
        };
        if self.asked.as_ref().is_some_and(|own| own.place == place) {
            return None;
        }
        let focus = match place.question {
            Some(_) => self.focus.clone(),
            None => self.go_on.clone(),
        };
        self.asked = Some(Asked {
            place,
            choice: None,
            seconds_open: 0,
            is_sending: false,
            trouble: None,
        });
        self.clock = Some(cx.spawn_in(window, async move |card, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                let ticked = card.update_in(cx, |card, window, cx| card.tick(window, cx));
                if ticked.is_err() {
                    return;
                }
            }
        }));
        Some(focus)
    }

    fn tick(&mut self, window: &Window, cx: &mut Context<PretestCard>) {
        let is_seen = std::mem::take(&mut self.was_drawn) && window.is_window_active();
        if let Some(asked) = self.asked.as_mut().filter(|own| is_seen && !own.is_sending) {
            asked.seconds_open += 1;
        }
        cx.notify();
    }

    fn task<'a>(&self, cx: &'a App) -> Option<&'a TakoTask> {
        let sessions = self.connection.read(cx).live_sessions();
        let live = sessions.session(self.session.as_ref()?)?;
        live.info().task.as_ref()
    }

    fn pick(&mut self, place: usize, window: &mut Window, cx: &mut Context<PretestCard>) {
        let Some(Pretest::Asks {
            question, choices, ..
        }) = self.task(cx).and_then(TakoTask::pretest)
        else {
            return;
        };
        let question = *question;
        if place == choices.len() {
            return self.send(PretestReply::DontKnow { question }, cx);
        }
        if place > choices.len() {
            return;
        }
        self.focus.focus(window, cx);
        if let Some(asked) = self.asked.as_mut().filter(|own| !own.is_sending) {
            asked.choice = Some(place);
            asked.trouble = None;
        }
        cx.notify();
    }

    fn says_how_sure(&mut self, confidence: Confidence, cx: &mut Context<PretestCard>) {
        let picked = self.asked.as_ref().and_then(|own| {
            Some(PretestReply::Pick {
                question: own.place.question?,
                choice: own.choice?,
                confidence,
            })
        });
        if let Some(reply) = picked {
            self.send(reply, cx);
        }
    }

    fn skip(&mut self, cx: &mut Context<PretestCard>) {
        let asks = self.asked.as_ref().and_then(|own| own.place.question);
        let reply = match asks {
            Some(_) => PretestReply::Skip,
            None => PretestReply::GoOn,
        };
        self.send(reply, cx);
    }

    fn send(&mut self, reply: PretestReply, cx: &mut Context<PretestCard>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        let Some(asked) = self.asked.as_mut().filter(|own| !own.is_sending) else {
            return;
        };
        asked.is_sending = true;
        asked.trouble = None;
        let place = asked.place.clone();
        let params = TaskPretestParams {
            session,
            task: place.task.clone(),
            reply,
            seconds: asked.seconds_open,
        };
        let sending = self
            .connection
            .update(cx, |connection, cx| connection.answer_pretest(params, cx));
        cx.notify();
        cx.spawn(async move |card, cx| {
            let Err(error) = sending.await else {
                return;
            };
            card.update(cx, |card, cx| {
                if let Some(asked) = card.asked.as_mut().filter(|own| own.place == place) {
                    asked.is_sending = false;
                    asked.trouble = Some(labels::task::tako_couldnt(
                        labels::explain::SEND_YOUR_ANSWER,
                        &error.to_string(),
                    ));
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn question(
        &self,
        asked: &Asked,
        (question, of): (usize, usize),
        text: &str,
        choices: &[String],
        cx: &Context<PretestCard>,
    ) -> Div {
        let skip = text_button(div().id("pretest-skip"), texts::SKIP, cx)
            .debug_selector(|| "pretest-skip".to_string())
            .flex()
            .gap(px(7.))
            .text_role(TextRole::Small, cx)
            .text_color(hsla(cx.palette().muted))
            .child(texts::ESC)
            .child(texts::SKIP)
            .on_click(cx.listener(|card, _, _, cx| card.skip(cx)));
        let head = div()
            .flex()
            .items_center()
            .child(question_title(texts::question_of(question, of), cx).flex_1())
            .child(skip);
        let rows = choices.iter().map(|text| visible(text));
        let rows = rows.chain([texts::DONT_KNOW.to_string()]).enumerate();
        let rows = rows.map(|(place, text)| {
            let look = Look {
                is_picked: asked.choice == Some(place),
                ..Look::default()
            };
            numbered_choice(place, text.clone(), look, cx)
                .id(("pretest-choice", place))
                .button_named(text)
                .debug_selector(move || format!("pretest-choice-{}", place + 1))
                .cursor_pointer()
                .on_click(cx.listener(move |card, _, window, cx| card.pick(place, window, cx)))
        });
        let card = cx.entity();
        let say = move |confidence, cx: &mut App| {
            card.update(cx, |card, cx| card.says_how_sure(confidence, cx));
        };
        let can_send = asked.choice.is_some() && !asked.is_sending;
        let how_sure = div()
            .mt(px(12.))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .text_role(TextRole::Detail, cx)
                    .text_color(hsla(cx.palette().muted))
                    .child(texts::HOW_SURE),
            )
            .child(levels(can_send, say, cx));
        self.card(cx)
            .debug_selector(|| "pretest-card".to_string())
            .child(head)
            .child(
                div()
                    .mt(px(4.))
                    .text_role(TextRole::Heading, cx)
                    .text_color(hsla(cx.palette().text))
                    .child(visible(text)),
            )
            .child(div().mt(px(6.)).flex().flex_col().children(rows))
            .child(how_sure)
    }

    fn card(&self, cx: &Context<PretestCard>) -> Div {
        question_card_on_its_own(cx)
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|card, _: &PickFirst, window, cx| card.pick(0, window, cx)))
            .on_action(cx.listener(|card, _: &PickSecond, window, cx| card.pick(1, window, cx)))
            .on_action(cx.listener(|card, _: &PickThird, window, cx| card.pick(2, window, cx)))
            .on_action(cx.listener(|card, _: &PickFourth, window, cx| card.pick(3, window, cx)))
            .on_action(cx.listener(|card, _: &SkipTheRest, _, cx| card.skip(cx)))
    }

    fn answers(
        &self,
        asked: &Asked,
        answers: &[PretestAnswer],
        look_for: &str,
        cx: &Context<PretestCard>,
    ) -> Div {
        let palette = cx.palette();
        let rows = answers.iter().enumerate();
        let rows = rows.map(|(place, answer)| self.answer(place, answer, cx));
        let kind = if asked.is_sending {
            ButtonKind::Waiting
        } else {
            ButtonKind::Primary
        };
        let go_on = button("pretest-go-on", texts::GO_ON, kind, cx)
            .debug_selector(|| "pretest-go-on".to_string())
            .track_focus(&self.go_on)
            .on_click(cx.listener(|card, _, _, cx| card.send(PretestReply::GoOn, cx)));
        self.card(cx)
            .debug_selector(|| "pretest-answers".to_string())
            .child(question_title(texts::BEFORE_YOU_LEARN, cx))
            .child(
                div()
                    .mt(px(6.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .children(rows),
            )
            .child(
                div()
                    .mt(px(18.))
                    .text_role(TextRole::Label, cx)
                    .text_color(hsla(palette.text))
                    .child(texts::look_for(look_for)),
            )
            .child(
                div()
                    .mt(px(3.))
                    .text_role(TextRole::Body, cx)
                    .text_color(hsla(palette.muted))
                    .child(texts::WRONG_GUESSES_HELP),
            )
            .child(div().mt(px(14.)).flex().child(go_on))
    }

    fn answer(&self, place: usize, answer: &PretestAnswer, cx: &Context<PretestCard>) -> Div {
        let palette = cx.palette();
        let (icon, color) = match answer.you {
            YouSaid::Right => (IconName::Check, palette.success),
            YouSaid::Wrong | YouSaid::DontKnow => (IconName::X, palette.error),
        };
        div()
            .debug_selector(move || format!("pretest-answer-{}", place + 1))
            .flex()
            .items_start()
            .gap(px(8.))
            .child(
                div()
                    .mt(px(3.))
                    .flex_none()
                    .child(Icon::new(icon).size(px(12.)).text_color(hsla(color))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_role(TextRole::Body, cx)
                    .text_color(hsla(palette.text))
                    .child(texts::pretest_answer(place, answer)),
            )
            .child(self.where_it_is(place, &answer.at, cx))
    }

    fn where_it_is(&self, place: usize, at: &ShownAt, cx: &Context<PretestCard>) -> AnyElement {
        let (text, opens) = match at {
            ShownAt::Code(line) => {
                let file = labels::practice::short_path(&visible(&line.path));
                let sessions = self.connection.read(cx).live_sessions();
                let live = self.session.as_ref().and_then(|own| sessions.session(own));
                let path =
                    live.and_then(|live| live.info().path_of_a_change(&line.repo, &line.path));
                let opens = path.map(|path| Opens::File(OpenInEditor::at_line(path, line.line)));
                (format!("{file}:{}", line.line), opens)
            }
            ShownAt::Page { url } => {
                let address = labels::practice::address(&visible(url));
                (address, Some(Opens::Page(url.clone())))
            }
        };
        let shown = div()
            .max_w(px(220.))
            .truncate()
            .text_role(TextRole::MonoSmall, cx)
            .text_color(hsla(cx.palette().tako_blue_text))
            .child(text.clone());
        let Some(opens) = opens else {
            return shown.into_any_element();
        };
        text_button(shown.id(("pretest-source", place)), text, cx)
            .debug_selector(move || format!("pretest-source-{}", place + 1))
            .hover(|link| link.underline())
            .on_click(cx.listener(move |_, _, _, cx| match &opens {
                Opens::File(file) => cx.emit(file.clone()),
                Opens::Page(url) => cx.open_url(url),
            }))
            .into_any_element()
    }
}

enum Opens {
    File(OpenInEditor),
    Page(String),
}

impl Render for PretestCard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<PretestCard>) -> impl IntoElement {
        self.was_drawn = true;
        let pretest = self.task(cx).and_then(TakoTask::pretest).cloned();
        let Some((asked, pretest)) = self.asked.as_ref().zip(pretest) else {
            return div();
        };
        let card = match &pretest {
            Pretest::Asks {
                question,
                of,
                text,
                choices,
            } => self.question(asked, (*question, *of), text, choices, cx),
            Pretest::Shows { answers, look_for } => self.answers(asked, answers, look_for, cx),
            Pretest::Coming | Pretest::NotReady => return div(),
        };
        let trouble = asked.trouble.clone().map(|text| {
            question_trouble(text, cx).debug_selector(|| "pretest-not-sent".to_string())
        });
        card.children(trouble)
    }
}
