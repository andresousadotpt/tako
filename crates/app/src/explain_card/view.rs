use std::path::PathBuf;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Context, Div, Focusable, InteractiveElement, IntoElement, ParentElement,
    Render, Stateful, StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::input::Escape;
use tako_protocol::explain::{ExplainBack, ExplainState, LineOfCode};
use tako_terminal::visible;

use super::{Asked, ExplainCard, KEY_CONTEXT, PickFirst, PickSecond, PickThird, has_reasons};
use crate::editor::view::OpenInEditor;
use crate::labels::explain as labels;
use crate::labels::learning_session::{ESC, NOT_CHECKED};
use crate::learning_session::row::{Ground, row};
use crate::parts::button::{ButtonKind, NamedButton, button, text_button};
use crate::parts::numbered_choice::{Look, numbered_choice};
use crate::parts::question_card::{
    Ended, ended, question_card, question_card_on_its_own, question_field, question_title,
    question_trouble,
};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

impl Render for ExplainCard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<ExplainCard>) -> impl IntoElement {
        self.was_drawn = true;
        let shown = self.asked().zip(self.explain(cx));
        let card = shown.map(|(asked, explain)| self.question(explain, asked, window, cx));
        div().children(card)
    }
}

impl ExplainCard {
    fn question(
        &self,
        explain: &ExplainBack,
        asked: &Asked,
        window: &Window,
        cx: &Context<ExplainCard>,
    ) -> Div {
        if matches!(explain.state, ExplainState::NotChecked { .. }) {
            return self.not_checked(asked, cx);
        }
        let palette = cx.palette();
        let is_focused = asked.field.focus_handle(cx).is_focused(window);
        let about = explain.about.as_ref().map(|file| {
            div()
                .debug_selector(|| "explain-about".to_string())
                .min_w_0()
                .truncate()
                .text_role(TextRole::Small, cx)
                .text_color(hsla(palette.muted))
                .child(labels::high_stakes(&visible(&file.path)))
        });
        let gap = match &explain.state {
            ExplainState::OneGap { gap, at, .. } => Some(self.gap(gap, at.as_ref(), cx)),
            _ => None,
        };
        let trouble = asked.trouble.clone().map(|text| {
            question_trouble(text, cx).debug_selector(|| "explain-not-sent".to_string())
        });
        let answers = if has_reasons(explain) {
            self.reasons(explain, cx)
        } else {
            self.sentence(explain, asked, is_focused, cx)
        };
        let teaches_you = self.teaches_you(cx);
        let card = if teaches_you {
            question_card_on_its_own(cx)
                .on_action(cx.listener(|card, _: &Escape, _, cx| card.skip(cx)))
        } else {
            question_card(cx)
        };
        let can_skip = teaches_you && !matches!(explain.state, ExplainState::OneGap { .. });
        card.debug_selector(|| "explain-card".to_string())
            .when(has_reasons(explain), |card| {
                card.key_context(KEY_CONTEXT)
                    .track_focus(&self.focus)
                    .on_action(cx.listener(|card, _: &PickFirst, _, cx| card.pick(0, cx)))
                    .on_action(cx.listener(|card, _: &PickSecond, _, cx| card.pick(1, cx)))
                    .on_action(cx.listener(|card, _: &PickThird, _, cx| card.pick(2, cx)))
            })
            .child(
                div()
                    .flex()
                    .gap(px(12.))
                    .items_center()
                    .child(question_title(labels::EXPLAIN_IT_BACK, cx).flex_1())
                    .children(about)
                    .children(can_skip.then(|| self.esc_skips(cx))),
            )
            .child(
                div()
                    .mt(px(4.))
                    .text_role(TextRole::Heading, cx)
                    .text_color(hsla(palette.text))
                    .child(visible(&explain.question)),
            )
            .child(answers)
            .children(gap)
            .children(trouble)
            .child(self.buttons(explain, asked, cx))
    }

    fn esc_skips(&self, cx: &Context<ExplainCard>) -> Stateful<Div> {
        text_button(div().id("explain-esc"), labels::SKIP, cx)
            .debug_selector(|| "explain-esc".to_string())
            .flex()
            .gap(px(7.))
            .text_role(TextRole::Small, cx)
            .text_color(hsla(cx.palette().muted))
            .child(ESC)
            .child(labels::SKIP)
            .on_click(cx.listener(|card, _, _, cx| card.skip(cx)))
    }

    fn not_checked(&self, asked: &Asked, cx: &Context<ExplainCard>) -> Div {
        let kind = |kind| match asked.is_sending {
            true => ButtonKind::Waiting,
            false => kind,
        };
        let again = button(
            "explain-check-again",
            labels::TRY_AGAIN,
            kind(ButtonKind::Secondary),
            cx,
        )
        .debug_selector(|| "explain-check-again".to_string())
        .on_click(cx.listener(|card, _, _, cx| card.check_again(cx)));
        let go_on = button("explain-skip", labels::GO_ON, kind(ButtonKind::Primary), cx)
            .debug_selector(|| "explain-skip".to_string())
            .on_click(cx.listener(|card, _, _, cx| card.skip(cx)));
        let text = div()
            .child(
                div()
                    .text_role(TextRole::Body, cx)
                    .text_color(hsla(cx.palette().soon))
                    .child(NOT_CHECKED),
            )
            .children(asked.trouble.clone().map(|text| question_trouble(text, cx)));
        let buttons = vec![again.into_any_element(), go_on.into_any_element()];
        row(Ground::Ice, text, buttons, cx).debug_selector(|| "explain-not-checked".to_string())
    }

    fn reasons(&self, explain: &ExplainBack, cx: &Context<ExplainCard>) -> Div {
        let picked = match &explain.state {
            ExplainState::OneGap { text, .. } => Some(text),
            _ => None,
        };
        let rows = explain.reasons.iter().enumerate().map(|(place, text)| {
            let is_picked = picked == Some(text);
            let look = Look {
                is_picked,
                is_muted: picked.is_some() && !is_picked,
                ..Look::default()
            };
            self.reason(place, visible(text), look, cx)
        });
        div().mt(px(6.)).flex().flex_col().children(rows)
    }

    fn reason(
        &self,
        place: usize,
        text: String,
        look: Look,
        cx: &Context<ExplainCard>,
    ) -> Stateful<Div> {
        numbered_choice(place, text.clone(), look, cx)
            .id(("explain-reason", place))
            .button_named(text)
            .debug_selector(move || format!("explain-reason-{}", place + 1))
            .cursor_pointer()
            .on_click(cx.listener(move |card, _, _, cx| card.pick(place, cx)))
    }

    fn sentence(
        &self,
        explain: &ExplainBack,
        asked: &Asked,
        is_focused: bool,
        cx: &Context<ExplainCard>,
    ) -> Div {
        let sent = match &explain.state {
            ExplainState::Checking { text, .. } | ExplainState::OneGap { text, .. } => Some(text),
            _ => None,
        };
        match sent.filter(|_| !asked.tries_again) {
            Some(text) => {
                let palette = cx.palette();
                div()
                    .debug_selector(|| "explain-sent".to_string())
                    .mt(px(8.))
                    .flex()
                    .items_center()
                    .min_h(px(38.))
                    .px(px(11.))
                    .py(px(6.))
                    .rounded(px(7.))
                    .border_1()
                    .border_color(hsla(palette.border_strong))
                    .bg(hsla(palette.background))
                    .text_role(TextRole::Body, cx)
                    .text_color(hsla(palette.muted))
                    .child(div().min_w_0().child(visible(text)))
            }
            None => question_field(&asked.field, 38., is_focused, cx)
                .debug_selector(|| "explain-field".to_string())
                .mt(px(8.)),
        }
    }

    fn gap(&self, gap: &str, at: Option<&LineOfCode>, cx: &Context<ExplainCard>) -> Div {
        let palette = cx.palette();
        let link = at.map(|at| self.link(at, cx));
        div()
            .debug_selector(|| "explain-gap".to_string())
            .mt(px(10.))
            .px(px(11.))
            .py(px(8.))
            .rounded(px(7.))
            .border_1()
            .border_color(hsla(palette.border))
            .bg(hsla(palette.subtle))
            .child(
                div()
                    .text_role(TextRole::Label, cx)
                    .text_color(hsla(palette.soon))
                    .child(labels::ONE_GAP),
            )
            .child(
                div()
                    .mt(px(3.))
                    .flex()
                    .flex_wrap()
                    .gap_x(px(5.))
                    .text_role(TextRole::Body, cx)
                    .text_color(hsla(palette.text))
                    .child(div().min_w_0().child(visible(gap)))
                    .children(link),
            )
    }

    fn link(&self, at: &LineOfCode, cx: &Context<ExplainCard>) -> AnyElement {
        let line = at.line;
        let see = labels::see(&visible(&at.path), line);
        let shown = div().child(see.clone());
        let Some(path) = self.path_of(at, cx) else {
            return shown.into_any_element();
        };
        shown
            .id("explain-line")
            .button_named(see)
            .debug_selector(|| "explain-line".to_string())
            .cursor_pointer()
            .hover(|link| link.underline())
            .on_click(cx.listener(move |_, _, _, cx| {
                cx.emit(OpenInEditor::at_line(path.clone(), line));
            }))
            .into_any_element()
    }

    fn path_of(&self, at: &LineOfCode, cx: &App) -> Option<PathBuf> {
        let sessions = self.connection.read(cx).live_sessions();
        let session = sessions.session(self.session.as_ref()?)?;
        session.info().path_of_a_change(&at.repo, &at.path)
    }

    fn buttons(&self, explain: &ExplainBack, asked: &Asked, cx: &Context<ExplainCard>) -> Div {
        let row = div().mt(px(10.)).flex().gap(px(8.));
        let skip_as = |kind, label: &'static str| {
            button("explain-skip", label, kind, cx)
                .debug_selector(|| "explain-skip".to_string())
                .on_click(cx.listener(|card, _, _, cx| card.skip(cx)))
        };
        let skip = |label| skip_as(ButtonKind::Secondary, label);
        let check = || {
            button("explain-check", labels::CHECK, ButtonKind::Primary, cx)
                .debug_selector(|| "explain-check".to_string())
                .on_click(cx.listener(|card, _, _, cx| card.check(cx)))
        };
        match &explain.state {
            ExplainState::Checking { .. } => row
                .child(button(
                    "explain-check",
                    labels::CHECKING,
                    ButtonKind::Waiting,
                    cx,
                ))
                .child(skip(labels::SKIP)),
            ExplainState::OneGap { .. } if has_reasons(explain) => {
                row.child(skip_as(ButtonKind::Primary, labels::GO_ON))
            }
            ExplainState::OneGap { .. } if asked.tries_again => {
                row.child(check()).child(skip(labels::GO_ON))
            }
            ExplainState::OneGap {
                can_try_again: true,
                ..
            } => row
                .child(
                    button("explain-again", labels::TRY_AGAIN, ButtonKind::Primary, cx)
                        .debug_selector(|| "explain-again".to_string())
                        .on_click(cx.listener(|card, _, window, cx| card.try_again(window, cx))),
                )
                .child(skip(labels::GO_ON)),
            ExplainState::OneGap { .. } => row.child(skip(labels::GO_ON)),
            _ if has_reasons(explain) => row.child(skip(labels::SKIP)),
            _ => row.child(check()).child(skip(labels::SKIP)),
        }
    }
}

pub fn how_it_ended(
    explain: &ExplainBack,
    goes_on: Option<String>,
    cx: &App,
) -> Option<AnyElement> {
    let (is_right, text) = match &explain.state {
        ExplainState::Right { why, .. } => (true, labels::right(&visible(why))),
        ExplainState::Owed { .. } => (false, labels::IT_WAITS.to_string()),
        _ => return None,
    };
    let ended = ended(
        Ended {
            is_right,
            text,
            detail: goes_on.map(IntoElement::into_any_element),
        },
        cx,
    );
    Some(
        ended
            .debug_selector(|| "explain-ended".to_string())
            .into_any_element(),
    )
}
