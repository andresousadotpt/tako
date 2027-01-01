use std::collections::HashMap;

use gpui::{
    App, AppContext, Context, Div, Entity, FocusHandle, Focusable, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Render, StatefulInteractiveElement, Styled, Subscription, Window,
    div, px,
};
use gpui_component::input::{Escape, InputEvent, InputState};
use tako_protocol::retro::{Retro, RetroReply, TaskRetroParams};
use tako_protocol::task::TaskId;
use tako_protocol::types::SessionId;

use crate::connection::Connection;
use crate::labels;
use crate::labels::learning_session::{TRY_AGAIN, WHATS_UNCLEAR, cant_save_this_note};
use crate::labels::retro as texts;
use crate::learning_session::row::{Ground, row, says, title};
use crate::parts::button::{ButtonKind, button};
use crate::parts::question_card::{question_field, question_trouble};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const FIELD_HEIGHT: f32 = 34.;

struct Asked {
    task: TaskId,
    teaches_you: bool,
    field: Entity<InputState>,
    is_sending: bool,
    trouble: Option<String>,
    _events: Subscription,
}

pub struct RetroCard {
    connection: Entity<Connection>,
    session: Option<SessionId>,
    asked: HashMap<SessionId, Asked>,
    seen_with_no_question: Option<SessionId>,
}

impl RetroCard {
    pub fn new(connection: Entity<Connection>) -> RetroCard {
        RetroCard {
            connection,
            session: None,
            asked: HashMap::new(),
            seen_with_no_question: None,
        }
    }

    pub fn follow(
        &mut self,
        session: &SessionId,
        window: &mut Window,
        cx: &mut Context<RetroCard>,
    ) -> bool {
        self.session = Some(session.clone());
        let sessions = self.connection.read(cx).live_sessions();
        let Some(live) = sessions.session(session) else {
            return false;
        };
        let task = live.info().task.as_ref();
        let open = task.filter(|task| task.retro == Some(Retro::Open));
        let Some((task, teaches_you)) =
            open.map(|task| (task.task.clone(), task.learning.is_some()))
        else {
            self.asked.remove(session);
            self.seen_with_no_question = Some(session.clone());
            return false;
        };
        let was_seen = self.seen_with_no_question.take().as_ref() == Some(session);
        let is_known = |asked: &Asked| asked.task == task;
        if !self.asked.get(session).is_some_and(is_known) {
            let asked = Asked::new(task, teaches_you, window, cx);
            self.asked.insert(session.clone(), asked);
        }
        was_seen
    }

    pub fn where_you_answer(&self, cx: &App) -> Option<FocusHandle> {
        Some(self.asked()?.field.focus_handle(cx))
    }

    #[cfg(test)]
    pub fn write(&self, words: &str, window: &mut Window, cx: &mut Context<RetroCard>) {
        if let Some(asked) = self.asked() {
            asked.field.update(cx, |field, cx| {
                field.set_value(words.to_string(), window, cx);
                field.focus(window, cx);
            });
        }
    }

    fn asked(&self) -> Option<&Asked> {
        self.asked.get(self.session.as_ref()?)
    }

    fn save(&mut self, cx: &mut Context<RetroCard>) {
        let text = self.asked().map(|asked| asked.field.read(cx).value());
        let text = text.unwrap_or_default().trim().to_string();
        if !text.is_empty() {
            self.send(RetroReply::Save { text }, cx);
        }
    }

    fn send(&mut self, reply: RetroReply, cx: &mut Context<RetroCard>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        let asked = self.asked.get_mut(&session);
        let Some(asked) = asked.filter(|asked| !asked.is_sending) else {
            return;
        };
        asked.is_sending = true;
        asked.trouble = None;
        let params = TaskRetroParams {
            session: session.clone(),
            task: asked.task.clone(),
            reply,
        };
        let sending = self
            .connection
            .update(cx, |connection, cx| connection.answer_retro(params, cx));
        cx.notify();
        cx.spawn(async move |card, cx| {
            let sent = sending.await;
            card.update(cx, |card, cx| {
                if let Some(asked) = card.asked.get_mut(&session) {
                    asked.is_sending = false;
                    let teaches_you = asked.teaches_you;
                    asked.trouble = sent.err().map(|error| match teaches_you {
                        true => cant_save_this_note(&error.to_string()),
                        false => {
                            labels::task::tako_couldnt(texts::SAVE_YOUR_NOTE, &error.to_string())
                        }
                    });
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

impl Asked {
    fn new(
        task: TaskId,
        teaches_you: bool,
        window: &mut Window,
        cx: &mut Context<RetroCard>,
    ) -> Asked {
        let field = cx.new(|cx| InputState::new(window, cx).placeholder(texts::ONE_LINE));
        let events = cx.subscribe(&field, |card, _, event, cx| match event {
            InputEvent::PressEnter { .. } => card.save(cx),
            InputEvent::Change | InputEvent::Focus | InputEvent::Blur => cx.notify(),
        });
        Asked {
            task,
            teaches_you,
            field,
            is_sending: false,
            trouble: None,
            _events: events,
        }
    }
}

impl RetroCard {
    fn not_saved(&self, asked: &Asked, trouble: &str, cx: &Context<RetroCard>) -> Div {
        let text = div()
            .flex()
            .flex_col()
            .gap(px(3.))
            .child(title(WHATS_UNCLEAR, cx))
            .child(says(asked.field.read(cx).value().trim().to_string(), cx))
            .child(
                div()
                    .text_role(TextRole::Detail, cx)
                    .text_color(hsla(cx.palette().error))
                    .child(trouble.to_string()),
            );
        let again = button("retro-again", TRY_AGAIN, ButtonKind::Primary, cx)
            .debug_selector(|| "retro-again".to_string())
            .on_click(cx.listener(|card, _, _, cx| card.save(cx)));
        row(Ground::Gray, text, vec![again.into_any_element()], cx)
            .py(px(11.))
            .debug_selector(|| "retro-not-saved".to_string())
    }
}

impl Render for RetroCard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<RetroCard>) -> impl IntoElement {
        let Some(asked) = self.asked() else {
            return div();
        };
        if let Some(trouble) = asked.trouble.as_ref().filter(|_| asked.teaches_you) {
            return self.not_saved(asked, trouble, cx);
        }
        let question = if asked.teaches_you {
            WHATS_UNCLEAR
        } else {
            texts::WHAT_SURPRISED_YOU
        };
        let palette = cx.palette();
        let is_focused = asked.field.focus_handle(cx).is_focused(window);
        let trouble = asked.trouble.clone().map(|text| {
            question_trouble(text, cx).debug_selector(|| "retro-not-saved".to_string())
        });
        div()
            .debug_selector(|| "retro-card".to_string())
            .on_action(cx.listener(|card, _: &Escape, _, cx| card.send(RetroReply::Skip, cx)))
            .flex()
            .flex_col()
            .px(px(15.))
            .py(px(12.))
            .rounded(px(10.))
            .border_1()
            .border_color(hsla(palette.border))
            .bg(hsla(palette.subtle))
            .child(
                div()
                    .text_role(TextRole::Label, cx)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(hsla(palette.text))
                    .child(question),
            )
            .child(
                question_field(&asked.field, FIELD_HEIGHT, is_focused, cx)
                    .debug_selector(|| "retro-field".to_string())
                    .mt(px(8.)),
            )
            .children(trouble)
            .child(
                div()
                    .mt(px(6.))
                    .text_role(TextRole::Detail, cx)
                    .text_color(hsla(palette.muted))
                    .child(texts::KEYS),
            )
    }
}
