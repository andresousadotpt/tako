use gpui::{
    AnyElement, App, Context, Div, InteractiveElement, IntoElement, ParentElement, Stateful,
    StatefulInteractiveElement, Styled, div, px,
};
use tako_protocol::blank::{Blank, BlankReply, BlankState};
use tako_protocol::explain::LineOfCode;
use tako_terminal::visible;

use super::{BlankCard, YourPart};
use crate::editor::view::OpenInEditor;
use crate::labels::blank::writes_it;
use crate::labels::practice::short_path;
use crate::labels::{explain, learning_session as texts};
use crate::learning_session::row::{Ground, row, says};
use crate::learning_session::versions::side_by_side;
use crate::parts::button::{ButtonKind, button, text_button};
use crate::parts::question_card::question_trouble;
use crate::parts::working::working;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Says {
    Change,
    TryAgain,
    GoOn,
}

impl BlankCard {
    pub(super) fn after_you_wrote_it(&self, part: &YourPart, cx: &Context<BlankCard>) -> Div {
        let blank = &part.blank;
        let versions = blank.versions.as_ref().map(|own| side_by_side(own, cx));
        let trouble = self.answering().and_then(|now| now.trouble.clone());
        let trouble = trouble
            .map(|text| question_trouble(text, cx).debug_selector(|| "blank-trouble".to_string()));
        div()
            .debug_selector(|| "your-part-after".to_string())
            .flex()
            .flex_col()
            .gap(px(14.))
            .children(versions)
            .children(self.what_the_coach_says(part, cx))
            .children(trouble)
    }

    fn what_the_coach_says(&self, part: &YourPart, cx: &Context<BlankCard>) -> Option<AnyElement> {
        let blank = &part.blank;
        match &blank.state {
            BlankState::Done { check: None } => Some(checking(cx)),
            BlankState::Done { check: Some(check) } => {
                let words = self.words(&visible(&check.why), check.at.as_ref(), part, cx);
                let named = blank.versions.is_none().then(|| {
                    div()
                        .text_role(TextRole::Detail, cx)
                        .text_color(hsla(cx.palette().muted))
                        .child(texts::COACH)
                });
                let buttons = part.waits.then(|| {
                    let goes_on_first = check.is_right || blank.versions.is_some();
                    self.change_or_go_on(blank, goes_on_first, cx)
                });
                Some(
                    div()
                        .debug_selector(|| "what-the-coach-says".to_string())
                        .children(named)
                        .child(words)
                        .children(buttons)
                        .into_any_element(),
                )
            }
            BlankState::NotChecked if part.waits => {
                let text = div()
                    .text_role(TextRole::Body, cx)
                    .text_color(hsla(cx.palette().soon))
                    .child(texts::NOT_CHECKED);
                let buttons = vec![
                    self.answer(Says::TryAgain, texts::TRY_AGAIN, ButtonKind::Secondary, cx),
                    self.answer(Says::GoOn, texts::GO_ON, ButtonKind::Primary, cx),
                ];
                let buttons = buttons.into_iter().map(IntoElement::into_any_element);
                let shown = row(Ground::Ice, text, buttons.collect(), cx)
                    .debug_selector(|| "your-part-not-checked".to_string());
                Some(shown.into_any_element())
            }
            BlankState::HandedBack if blank.versions.is_none() => {
                let text = writes_it(&blank.by.name, blank.identifier());
                Some(says(text, cx).into_any_element())
            }
            BlankState::HandedBack if part.waits => {
                let go_on = self.answer(Says::GoOn, texts::GO_ON, ButtonKind::Primary, cx);
                Some(div().flex().child(go_on).into_any_element())
            }
            BlankState::New
            | BlankState::Refused
            | BlankState::Open
            | BlankState::NotChecked
            | BlankState::HandedBack => None,
        }
    }

    fn change_or_go_on(&self, blank: &Blank, goes_on_first: bool, cx: &Context<BlankCard>) -> Div {
        let change = if blank.versions.is_some() {
            texts::CHANGE_MINE
        } else {
            texts::CHANGE_IT
        };
        let (first, second) = if goes_on_first {
            ((Says::GoOn, texts::GO_ON), (Says::Change, change))
        } else {
            ((Says::Change, change), (Says::GoOn, texts::GO_ON))
        };
        div()
            .mt(px(14.))
            .flex()
            .gap(px(8.))
            .child(self.answer(first.0, first.1, ButtonKind::Primary, cx))
            .child(self.answer(second.0, second.1, ButtonKind::Secondary, cx))
    }

    fn answer(
        &self,
        says: Says,
        label: &'static str,
        kind: ButtonKind,
        cx: &Context<BlankCard>,
    ) -> Stateful<Div> {
        let is_sending = self.answering().is_some_and(|now| now.is_sending);
        let kind = if is_sending {
            ButtonKind::Waiting
        } else {
            kind
        };
        let id = match says {
            Says::Change => "blank-change",
            Says::TryAgain => "blank-check-again",
            Says::GoOn => "blank-go-on",
        };
        button(id, label, kind, cx)
            .debug_selector(move || id.to_string())
            .on_click(cx.listener(move |card, _, _, cx| match says {
                Says::Change => {
                    card.write_it(cx);
                    card.send(BlankReply::ChangeIt, cx);
                }
                Says::TryAgain => card.send(BlankReply::CheckAgain, cx),
                Says::GoOn => card.send(BlankReply::GoOn, cx),
            }))
    }

    fn words(
        &self,
        why: &str,
        at: Option<&LineOfCode>,
        part: &YourPart,
        cx: &Context<BlankCard>,
    ) -> Div {
        let link = at.map(|at| self.link(at, part, cx));
        div()
            .flex()
            .flex_wrap()
            .gap_x(px(5.))
            .text_role(TextRole::Body, cx)
            .text_color(hsla(cx.palette().text))
            .child(div().min_w_0().child(why.to_string()))
            .children(link)
    }

    fn link(&self, at: &LineOfCode, part: &YourPart, cx: &Context<BlankCard>) -> AnyElement {
        let text = explain::see_all_of(&short_path(&visible(&at.path)), at.line);
        let sessions = self.connection.read(cx).live_sessions();
        let live = sessions.session(&part.session);
        let path = live.and_then(|live| live.info().path_of_a_change(&at.repo, &at.path));
        let Some(path) = path else {
            return div().child(text).into_any_element();
        };
        let line = at.line;
        text_button(div().id("blank-line"), text.clone(), cx)
            .debug_selector(|| "blank-line".to_string())
            .hover(|link| link.underline())
            .child(text)
            .on_click(cx.listener(move |_, _, _, cx| {
                cx.emit(OpenInEditor::at_line(path.clone(), line));
            }))
            .into_any_element()
    }
}

fn checking(cx: &App) -> AnyElement {
    let text = div()
        .flex()
        .items_center()
        .gap(px(10.))
        .child(working(cx))
        .child(says(explain::CHECKING, cx));
    row(Ground::Plain, text, Vec::new(), cx)
        .debug_selector(|| "the-coach-checks".to_string())
        .into_any_element()
}
