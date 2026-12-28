use gpui::{
    AnyElement, App, ClickEvent, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, px,
};

use super::{Reset, ResetLearnerModel};
use crate::parts::button::{ButtonKind, button};
use crate::parts::error_line::{ASK_AN_AGENT, error_box};
use crate::settings_page::labels::reset as labels;
use crate::settings_page::parts::{RowLook, detail_text, row};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const ROW: &str = "reset-learner-model";

pub fn draw(model: &Entity<ResetLearnerModel>, look: RowLook, cx: &App) -> AnyElement {
    let now = model.read(cx);
    match &now.reset {
        Reset::Failed(why) => failed(model, why, cx),
        Reset::Done => {
            let done = div()
                .debug_selector(|| "learner-model-is-reset".to_string())
                .flex_none()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(cx.palette().success))
                .child(labels::DONE);
            row(look, done, cx)
        }
        Reset::Running => {
            let runs = button(ROW, labels::RESETTING, ButtonKind::Waiting, cx);
            row(look, runs, cx)
        }
        Reset::NotYet if now.can_reset(cx) => {
            let ask = button(ROW, labels::RESET, ButtonKind::Secondary, cx)
                .debug_selector(|| ROW.to_string())
                .text_color(hsla(cx.palette().error))
                .on_click(on(model, ResetLearnerModel::ask));
            row(look, ask, cx)
        }
        Reset::NotYet => {
            let nothing = detail_text(labels::KNOWS_NOTHING, false, cx).into_any_element();
            let look = match now.knows_you {
                Some(false) => RowLook {
                    detail: Some(nothing),
                    ..look
                },
                _ => look,
            };
            let off = button(ROW, labels::RESET, ButtonKind::Disabled, cx)
                .debug_selector(|| ROW.to_string());
            row(look, off, cx)
        }
    }
}

pub fn failure(model: &Entity<ResetLearnerModel>, cx: &App) -> Option<AnyElement> {
    match &model.read(cx).reset {
        Reset::Failed(why) => Some(failed(model, why, cx)),
        _ => None,
    }
}

fn failed(model: &Entity<ResetLearnerModel>, why: &str, cx: &App) -> AnyElement {
    let text = div()
        .flex()
        .flex_col()
        .gap(px(3.))
        .child(
            div()
                .text_role(TextRole::Button, cx)
                .child(labels::CANT_RESET),
        )
        .child(why.to_string())
        .children(model.read(cx).ask_error.clone());
    let again = button("reset-again", labels::TRY_AGAIN, ButtonKind::Secondary, cx)
        .debug_selector(|| "reset-again".to_string())
        .on_click(on(model, |reset, _, cx| reset.reset(cx)));
    let why = why.to_string();
    let ask = button(
        "ask-about-the-reset",
        ASK_AN_AGENT,
        ButtonKind::Secondary,
        cx,
    )
    .debug_selector(|| "ask-about-the-reset".to_string())
    .on_click(on(model, move |reset, _, cx| {
        reset.ask_an_agent(why.clone(), cx)
    }));
    error_box(text, vec![again, ask], cx)
        .debug_selector(|| "learner-model-not-reset".to_string())
        .into_any_element()
}

fn on(
    model: &Entity<ResetLearnerModel>,
    act: impl Fn(&mut ResetLearnerModel, &mut Window, &mut Context<ResetLearnerModel>) + 'static,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let model = model.downgrade();
    move |_, window, cx| {
        model.update(cx, |model, cx| act(model, window, cx)).ok();
    }
}
