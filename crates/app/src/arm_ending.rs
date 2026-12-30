use std::env;
use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, Div, InteractiveElement, IntoElement, ParentElement, Stateful,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use tako_app::live_sessions::{Ending, Refusal, Starting};
use tako_protocol::arm::{ArmFailed, ArmId};
use tako_protocol::code;
use tako_protocol::trust::TrustPlace;

use crate::parts::button::{ButtonKind, button};
use crate::parts::error_line::{ask_button, error_box, error_box_with_buttons_below};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};
use crate::transcript_view::{Rows, muted};
use crate::trust::banner::review_button;
use crate::{getting_an_agent, labels};

#[derive(Debug, Clone, Copy)]
pub struct Details {
    pub index: usize,
    pub open: bool,
}

pub fn render(rows: &Rows, ending: &Ending, details: Details, cx: &App) -> AnyElement {
    let sign_in = is_signed_out(ending)
        .then(|| getting_an_agent::sign_in(rows, cx))
        .flatten();
    if let Some(sign_in) = sign_in {
        return sign_in;
    }
    match ending {
        Ending::EmptyTranscript => named(
            "empty-transcript",
            muted(labels::EMPTY_TRANSCRIPT.to_string(), cx),
        ),
        Ending::ArmFailed(failure, None) if failure.code == code::AGENT_NOT_READY => {
            getting_an_agent::failed(rows, failure, details, cx)
        }
        Ending::ArmFailed(failure, refusal) => match what_to_review(rows, failure, cx) {
            Some(place) => not_trusted(rows, failure, place, cx),
            None => arm_failed(rows, failure, refusal.as_ref(), cx),
        },
        Ending::TurnFailed(failure) if failure.code == code::CANT_SAVE_A_COPY => {
            not_saved(rows, failure, cx)
        }
        Ending::TurnFailed(failure) => turn_failed(rows, failure, cx),
        Ending::GettingReady { agent } => getting_an_agent::getting_ready(rows, agent, cx),
        Ending::StartingAgain(starting) => starting_again(&rows.arm, *starting, cx),
    }
}

fn is_signed_out(ending: &Ending) -> bool {
    match ending {
        Ending::ArmFailed(failure, _) | Ending::TurnFailed(failure) => {
            failure.code == code::AGENT_SIGNED_OUT
        }
        _ => false,
    }
}

pub fn is_not_trusted(ending: &Ending) -> bool {
    matches!(ending, Ending::ArmFailed(failure, _) if failure.code == code::NOT_TRUSTED)
}

fn what_to_review(rows: &Rows, failure: &ArmFailed, cx: &App) -> Option<TrustPlace> {
    if failure.code != code::NOT_TRUSTED {
        return None;
    }
    let view = rows.view.upgrade()?;
    view.read(cx).what_to_review(&rows.arm, cx)
}

fn not_trusted(rows: &Rows, failure: &ArmFailed, place: TrustPlace, cx: &App) -> AnyElement {
    let view = rows.view.clone();
    let review = review_button(
        move |_, _, cx| {
            view.update(cx, |view, cx| view.review_trust(place.clone(), cx))
                .ok();
        },
        cx,
    );
    let text = div().child(failure.message.clone());
    error_box_with_buttons_below(text, vec![review], cx).into_any_element()
}

pub fn new_agent_session(arm: &ArmId, cx: &App) -> AnyElement {
    let line = || div().flex_1().h(px(1.)).bg(hsla(cx.palette().border));
    div()
        .debug_selector(|| "new-agent-session".to_string())
        .flex()
        .items_center()
        .gap_3()
        .child(line())
        .child(
            div()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(cx.palette().muted))
                .child(labels::new_agent_session(arm)),
        )
        .child(line())
        .into_any_element()
}

fn named(name: &'static str, element: AnyElement) -> AnyElement {
    div()
        .debug_selector(move || name.to_string())
        .child(element)
        .into_any_element()
}

fn arm_failed(rows: &Rows, failure: &ArmFailed, refusal: Option<&Refusal>, cx: &App) -> AnyElement {
    let text = div()
        .child(labels::arm_failed(failure))
        .children(refusal.map(|refusal| refused(refusal, cx)));
    let can_start = refusal.is_none_or(|refusal| refusal.gone_worktree.is_none());
    let buttons = can_start
        .then(|| start_again_button(rows, cx))
        .into_iter()
        .chain([ask_about(rows, cx)])
        .collect();
    with_ask_error(rows, error_box(text, buttons, cx), cx)
}

fn refused(refusal: &Refusal, cx: &App) -> impl IntoElement {
    let home = env::home_dir();
    let worktree = refusal
        .gone_worktree
        .as_ref()
        .map(|path| labels::home_path(path, home.as_deref()));
    div()
        .debug_selector(|| "start-refused".to_string())
        .pt(px(15.))
        .child(
            div()
                .text_role(TextRole::Button, cx)
                .child(labels::cant_start_again(&refusal.reason)),
        )
        .children(worktree.map(|path| div().text_role(TextRole::MonoSmall, cx).child(path)))
}

fn not_saved(rows: &Rows, failure: &ArmFailed, cx: &App) -> AnyElement {
    let connection = rows.connection.read(cx);
    let live = connection.live_sessions().session(&rows.session);
    let arm = live.and_then(|live| live.arm_info(&rows.arm));
    let buttons = arm
        .is_some_and(|arm| arm.prompt_waits)
        .then(|| try_again_button(rows, cx))
        .into_iter()
        .chain([ask_about(rows, cx)])
        .collect();
    let text = div().child(failure.message.clone());
    with_ask_error(rows, error_box(text, buttons, cx), cx)
}

fn turn_failed(rows: &Rows, failure: &ArmFailed, cx: &App) -> AnyElement {
    let text = div()
        .child(labels::TURN_FAILED)
        .child(div().child(failure.message.clone()))
        .child(
            div()
                .text_color(hsla(cx.palette().text_soft))
                .child(labels::still_runs(&rows.arm)),
        );
    with_ask_error(rows, error_box(text, vec![ask_about(rows, cx)], cx), cx)
}

fn starting_again(arm: &ArmId, starting: Starting, cx: &App) -> AnyElement {
    let palette = cx.palette();
    div()
        .debug_selector(|| "starting-again".to_string())
        .px_3()
        .py(px(10.))
        .rounded(px(6.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.subtle))
        .text_role(TextRole::Detail, cx)
        .child(
            div()
                .text_color(hsla(palette.text))
                .child(labels::STARTING_AGAIN),
        )
        .child(
            div()
                .text_color(hsla(palette.muted))
                .child(labels::how_it_starts(arm, starting)),
        )
        .into_any_element()
}

fn start_again_button(rows: &Rows, cx: &App) -> Stateful<Div> {
    let connection = rows.connection.clone();
    let arm = rows.arm.clone();
    button(
        "start-again",
        labels::START_AGAIN,
        ButtonKind::Secondary,
        cx,
    )
    .debug_selector(|| "start-again".to_string())
    .on_click(move |_, _, cx| {
        connection.update(cx, |connection, cx| {
            connection.start_arm_again(arm.clone(), cx)
        });
    })
}

fn try_again_button(rows: &Rows, cx: &App) -> Stateful<Div> {
    let connection = rows.connection.clone();
    let arm = rows.arm.clone();
    button("try-again", labels::TRY_AGAIN, ButtonKind::Secondary, cx)
        .debug_selector(|| "try-again".to_string())
        .on_click(move |_, _, cx| {
            connection.update(cx, |connection, cx| {
                connection.try_the_turn_again(arm.clone(), cx)
            });
        })
}

fn ask_about(rows: &Rows, cx: &App) -> Stateful<Div> {
    let view = rows.view.clone();
    let arm = rows.arm.clone();
    let ask = Rc::new(move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
        view.update(cx, |view, cx| view.ask_an_agent(&arm, cx)).ok();
    });
    ask_button("ask-an-agent", ask, cx)
}

fn with_ask_error(rows: &Rows, error_box: Div, cx: &App) -> AnyElement {
    let ask_error = rows
        .view
        .upgrade()
        .and_then(|view| view.read(cx).ask_error_of(&rows.arm).cloned());
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(error_box)
        .children(ask_error.map(|error| {
            div()
                .debug_selector(|| "ask-error".to_string())
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(cx.palette().error))
                .child(error)
        }))
        .into_any_element()
}
