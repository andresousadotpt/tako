mod checked;
pub mod in_thread;

use std::collections::HashMap;
use std::path::PathBuf;

use gpui::{
    Context, Div, Entity, EventEmitter, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use tako_protocol::blank::{Blank, BlankReply, TaskBlankParams};
use tako_protocol::task::TaskId;
use tako_protocol::types::SessionId;
use tako_terminal::visible;

use crate::connection::Connection;
use crate::editor::view::OpenInEditor;
use crate::labels;
use crate::labels::blank as texts;
use crate::parts::button::{ButtonKind, button};
use crate::parts::question_card::{question_title, question_trouble};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

type OfTask = (SessionId, TaskId);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YourPart {
    pub session: SessionId,
    pub task: TaskId,
    pub blank: Blank,
    pub waits: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WhereToWrite {
    pub path: PathBuf,
    pub line: u32,
}

#[derive(Default)]
struct Answering {
    is_writing: bool,
    is_sending: bool,
    trouble: Option<String>,
}

pub struct BlankCard {
    connection: Entity<Connection>,
    part: Option<YourPart>,
    write_at: Option<WhereToWrite>,
    is_in_the_diff: bool,
    answering: HashMap<OfTask, Answering>,
}

impl EventEmitter<OpenInEditor> for BlankCard {}

impl BlankCard {
    pub fn new(connection: Entity<Connection>) -> BlankCard {
        BlankCard {
            connection,
            part: None,
            write_at: None,
            is_in_the_diff: true,
            answering: HashMap::new(),
        }
    }

    pub fn show(
        &mut self,
        part: Option<YourPart>,
        write_at: Option<WhereToWrite>,
        is_in_the_diff: bool,
        cx: &mut Context<BlankCard>,
    ) {
        let is_same =
            self.part == part && self.write_at == write_at && self.is_in_the_diff == is_in_the_diff;
        if !is_same {
            self.part = part;
            self.write_at = write_at;
            self.is_in_the_diff = is_in_the_diff;
            cx.notify();
        }
    }

    pub fn is_in_the_diff(&self) -> bool {
        self.is_in_the_diff
    }

    fn of_task(&self) -> Option<OfTask> {
        let part = self.part.as_ref()?;
        Some((part.session.clone(), part.task.clone()))
    }

    fn answering(&self) -> Option<&Answering> {
        self.answering.get(&self.of_task()?)
    }

    fn write_it(&mut self, cx: &mut Context<BlankCard>) {
        let (Some(of_task), Some(at)) = (self.of_task(), &self.write_at) else {
            return;
        };
        cx.emit(OpenInEditor::at_line(at.path.clone(), at.line));
        self.answering.entry(of_task).or_default().is_writing = true;
        cx.notify();
    }

    fn send(&mut self, reply: BlankReply, cx: &mut Context<BlankCard>) {
        let Some(of_task) = self.of_task() else {
            return;
        };
        let answering = self.answering.entry(of_task.clone()).or_default();
        if answering.is_sending {
            return;
        }
        answering.is_sending = true;
        answering.trouble = None;
        let (session, task) = of_task.clone();
        let params = TaskBlankParams {
            session,
            task,
            reply,
        };
        let sent = self
            .connection
            .update(cx, |connection, cx| connection.answer_blank(params, cx));
        cx.notify();
        cx.spawn(async move |card, cx| {
            let sent = sent.await;
            card.update(cx, |card, cx| {
                let answering = card.answering.entry(of_task).or_default();
                answering.is_sending = false;
                answering.trouble = sent.err().map(|error| {
                    labels::task::tako_couldnt(texts::SEND_YOUR_ANSWER, &error.to_string())
                });
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn what_is_yours(&self, blank: &Blank, cx: &Context<BlankCard>) -> Div {
        let palette = cx.palette();
        let name = div().min_w_0().truncate();
        let row = div()
            .min_w_0()
            .flex()
            .gap(px(7.))
            .text_role(TextRole::Mono, cx)
            .text_color(hsla(palette.text));
        let Some(left_at) = blank.only_line else {
            return row.child(name.child(visible(&blank.name)));
        };
        let line = self.write_at.as_ref().map_or(left_at, |at| at.line);
        row.child(
            div()
                .flex_none()
                .debug_selector(|| "blank-only-line".to_string())
                .child(texts::line_number(line)),
        )
        .child(
            name.text_color(hsla(palette.muted))
                .child(texts::in_the_function(&blank.name)),
        )
    }

    fn buttons(&self, cx: &Context<BlankCard>) -> Div {
        let answering = self.answering();
        let is_sending = answering.is_some_and(|answering| answering.is_sending);
        let is_writing = answering.is_some_and(|answering| answering.is_writing);
        let kind = |kind| match is_sending {
            true => ButtonKind::Waiting,
            false => kind,
        };
        let first = if is_writing {
            button("blank-done", texts::DONE, kind(ButtonKind::Primary), cx)
                .debug_selector(|| "blank-done".to_string())
                .on_click(cx.listener(|card, _, _, cx| card.send(BlankReply::Done, cx)))
        } else {
            button(
                "blank-write",
                texts::WRITE_IT,
                kind(ButtonKind::Primary),
                cx,
            )
            .debug_selector(|| "blank-write".to_string())
            .on_click(cx.listener(|card, _, _, cx| card.write_it(cx)))
        };
        let hand_back = button(
            "blank-hand-back",
            texts::HAND_IT_BACK,
            kind(ButtonKind::Secondary),
            cx,
        )
        .debug_selector(|| "blank-hand-back".to_string())
        .on_click(cx.listener(|card, _, _, cx| card.send(BlankReply::HandBack, cx)));
        div()
            .mt(px(3.))
            .flex()
            .gap(px(8.))
            .child(first)
            .child(hand_back)
    }
}

impl Render for BlankCard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<BlankCard>) -> impl IntoElement {
        let Some(part) = &self.part else {
            return div();
        };
        if !part.blank.is_open() {
            return self.after_you_wrote_it(part, cx);
        }
        let palette = cx.palette();
        let trouble = self.answering().and_then(|now| now.trouble.clone());
        let trouble = trouble
            .map(|text| question_trouble(text, cx).debug_selector(|| "blank-trouble".to_string()));
        let head = div()
            .flex()
            .items_center()
            .gap(px(18.))
            .child(question_title(texts::YOURS_TO_WRITE, cx).flex_none())
            .child(self.what_is_yours(&part.blank, cx));
        div()
            .debug_selector(|| "blank-card".to_string())
            .flex()
            .flex_col()
            .px(px(13.))
            .py(px(8.))
            .rounded(px(6.))
            .border_1()
            .border_color(hsla(palette.ice_strong))
            .bg(hsla(palette.ice))
            .child(head)
            .child(
                div()
                    .text_role(TextRole::Body, cx)
                    .text_color(hsla(palette.text))
                    .child(visible(&part.blank.decide)),
            )
            .child(self.buttons(cx))
            .children(trouble)
    }
}
