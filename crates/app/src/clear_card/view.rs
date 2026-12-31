use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, Div, Focusable, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use tako_terminal::visible;

use super::{Asked, BackToProgress, ClearCard, KEY_CONTEXT, NotNow, Verdict};
use crate::labels::clear_card as labels;
use crate::parts::button::{ButtonKind, button};
use crate::parts::question_card::{
    Ended, ended, question_card, question_field, question_title, question_trouble,
};
use crate::parts::repo_badge::{BadgeSize, badge_unless_scratch};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const FIELD_HEIGHT: f32 = 38.;

impl Render for ClearCard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<ClearCard>) -> impl IntoElement {
        self.is_in_front_of_you(window.is_window_active());
        let shown = self.asked.as_ref().map(|asked| match &asked.verdict {
            Verdict::Right { why, left } => {
                let why = why.as_deref().map(visible);
                let text = labels::right(why.as_deref());
                over(true, text, Some(labels::off_your_ledger(*left)), cx)
            }
            Verdict::Stays => over(false, labels::IT_STAYS.to_string(), None, cx),
            _ => question(asked, window, cx),
        });
        div().children(shown)
    }
}

fn question(asked: &Asked, window: &Window, cx: &Context<ClearCard>) -> Div {
    let palette = cx.palette();
    let is_focused = asked.field.focus_handle(cx).is_focused(window);
    let field = question_field(&asked.field, FIELD_HEIGHT, is_focused, cx)
        .debug_selector(|| "clear-field".to_string())
        .mt(px(10.));
    question_card(cx)
        .debug_selector(|| "clear-card".to_string())
        .key_context(KEY_CONTEXT)
        .on_action(cx.listener(|card, _: &NotNow, _, cx| card.close(cx)))
        .child(head(asked, cx))
        .child(
            div()
                .mt(px(6.))
                .text_role(TextRole::Heading, cx)
                .text_color(hsla(palette.text))
                .child(labels::WHAT_AND_WHY),
        )
        .child(field)
        .children(verdict(&asked.verdict, cx))
        .child(buttons(asked, cx))
}

fn head(asked: &Asked, cx: &Context<ClearCard>) -> Div {
    let palette = cx.palette();
    let small = |color| div().text_role(TextRole::Small, cx).text_color(hsla(color));
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .child(question_title(labels::CLEAR_ONE, cx).flex_none())
        .child(
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .gap(px(6.))
                .children(badge_unless_scratch(
                    &asked.what.repo.0,
                    BadgeSize::Medium,
                    cx,
                ))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_role(TextRole::MonoSmall, cx)
                        .text_color(hsla(palette.muted))
                        .child(visible(&asked.what.path)),
                ),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .gap(px(6.))
                .child(small(palette.muted).child(labels::ESC))
                .child(small(palette.muted).child(labels::NOT_NOW)),
        )
}

fn verdict(verdict: &Verdict, cx: &Context<ClearCard>) -> Option<AnyElement> {
    let palette = cx.palette();
    match verdict {
        Verdict::Gap(gap) => Some(one_gap(gap.as_deref(), cx).into_any_element()),
        Verdict::NotChecked(why) => {
            let says = question_trouble(labels::not_checked(*why), cx)
                .debug_selector(|| "clear-not-checked".to_string())
                .text_color(hsla(palette.soon));
            Some(says.into_any_element())
        }
        Verdict::NotSent(why) => {
            let says =
                question_trouble(visible(why), cx).debug_selector(|| "clear-not-saved".to_string());
            Some(says.into_any_element())
        }
        Verdict::NoneYet | Verdict::Right { .. } | Verdict::Stays => None,
    }
}

fn one_gap(gap: Option<&str>, cx: &Context<ClearCard>) -> Div {
    let palette = cx.palette();
    let gap = gap.map(visible);
    let gap = gap.unwrap_or_else(|| labels::SOMETHING_IS_MISSING.to_string());
    div()
        .debug_selector(|| "clear-gap".to_string())
        .flex()
        .flex_col()
        .gap(px(3.))
        .mt(px(10.))
        .px(px(11.))
        .py(px(8.))
        .rounded(px(7.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.background))
        .child(
            div()
                .text_role(TextRole::Label, cx)
                .text_color(hsla(palette.soon))
                .child(labels::ONE_GAP),
        )
        .child(
            div()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.text))
                .child(gap),
        )
}

fn buttons(asked: &Asked, cx: &Context<ClearCard>) -> Div {
    let check = if asked.checking.is_some() {
        button("clear-check", labels::CHECKING, ButtonKind::Waiting, cx)
    } else {
        let says = match asked.verdict {
            Verdict::NoneYet => labels::CHECK,
            _ => labels::TRY_AGAIN,
        };
        button("clear-check", says, ButtonKind::Primary, cx)
            .on_click(cx.listener(|card, _, _, cx| card.check(cx)))
    };
    let not_now = button("clear-not-now", labels::NOT_NOW, ButtonKind::Secondary, cx)
        .debug_selector(|| "clear-not-now".to_string())
        .on_click(cx.listener(|card, _, _, cx| card.close(cx)));
    div()
        .flex()
        .mt(px(12.))
        .gap(px(8.))
        .child(check.debug_selector(|| "clear-check".to_string()))
        .child(not_now)
}

fn over(is_right: bool, text: String, detail: Option<String>, cx: &Context<ClearCard>) -> Div {
    let back = button(
        "back-to-progress",
        labels::BACK_TO_PROGRESS,
        ButtonKind::Secondary,
        cx,
    )
    .debug_selector(|| "back-to-progress".to_string())
    .on_click(cx.listener(|card, _, _, cx| {
        card.close(cx);
        cx.emit(BackToProgress);
    }));
    let says = Ended {
        is_right,
        text,
        detail: detail.map(IntoElement::into_any_element),
    };
    ended(says, cx)
        .debug_selector(|| "clear-ended".to_string())
        .when(!is_right, |over| over.items_center())
        .child(div().flex().flex_none().items_center().child(back))
}
