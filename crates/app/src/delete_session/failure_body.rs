use gpui::{
    App, ClickEvent, Context, Div, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};

use super::dialog::{Dialog, detail};
use super::failure::{BusyArm, Shown, title};
use super::{DeleteSession, Failed};
use crate::parts::button::{ButtonKind, button};
use crate::parts::dialog::title_line;
use crate::parts::error_line::ASK_AN_AGENT;
use crate::parts::repo_badge::{BadgeSize, repo_badge};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const CLOSE: &str = "Close";
const TRY_AGAIN: &str = "Try again";
const LONGEST_OUTPUT: f32 = 256.;

pub fn dialog(failed: &Failed, cx: &Context<DeleteSession>) -> Dialog {
    let failure = &failed.failure;
    let (shown, after) = match &failure.shown {
        Shown::Output { command, output } => (
            output_box(command.as_deref(), output, cx).into_any_element(),
            detail(failure.after.clone(), cx),
        ),
        Shown::Arms(arms) => (
            arm_list(arms, cx).into_any_element(),
            div().child(failure.after.clone()),
        ),
    };
    let ask_error = failed
        .ask_error
        .as_ref()
        .map(|error| ask_error_line(error, cx).into_any_element());
    let content = [
        red_title(&failed.named.title, cx).into_any_element(),
        div().child(failure.why.clone()).into_any_element(),
        shown,
        after.into_any_element(),
    ];
    Dialog {
        id: "delete-session-failed",
        width: 480.,
        gap: 14.,
        content: content
            .into_iter()
            .chain(ask_error)
            .chain([buttons(cx).into_any_element()])
            .collect(),
    }
}

fn red_title(session: &str, cx: &App) -> Div {
    let error = hsla(cx.palette().error);
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(div().flex_none().size_2().rounded_full().bg(error))
        .child(
            title_line(cx)
                .min_w_0()
                .text_color(error)
                .child(title(session)),
        )
}

fn output_box(command: Option<&str>, output: &str, cx: &App) -> impl IntoElement {
    let palette = cx.palette();
    div()
        .id("delete-session-output")
        .flex()
        .flex_col()
        .gap_1()
        .max_h(px(LONGEST_OUTPUT))
        .overflow_y_scroll()
        .px(px(10.))
        .py_2()
        .rounded(px(6.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.sidebar))
        .children(command.map(|command| {
            div()
                .text_role(TextRole::MonoSmall, cx)
                .line_height(px(15.))
                .text_color(hsla(palette.label))
                .child(command.to_string())
        }))
        .child(
            div()
                .text_role(TextRole::Mono, cx)
                .text_color(hsla(palette.text))
                .child(output.to_string()),
        )
}

fn arm_list(arms: &[BusyArm], cx: &App) -> impl IntoElement {
    let palette = cx.palette();
    div()
        .rounded(px(8.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.background))
        .children(arms.iter().map(|arm| arm_row(arm, cx)))
}

fn arm_row(arm: &BusyArm, cx: &App) -> impl IntoElement {
    let palette = cx.palette();
    div()
        .flex()
        .items_center()
        .gap_2()
        .h(px(32.))
        .px_3()
        .child(repo_badge(&arm.badge, BadgeSize::Large, cx))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(hsla(palette.text))
                .child(arm.name.clone()),
        )
        .child(
            div()
                .flex_none()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.muted))
                .child(arm.state),
        )
}

fn ask_error_line(error: &str, cx: &App) -> Div {
    div()
        .debug_selector(|| "delete-session-ask-error".to_string())
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(cx.palette().error))
        .child(error.to_string())
}

fn buttons(cx: &Context<DeleteSession>) -> Div {
    div()
        .flex()
        .items_center()
        .justify_end()
        .gap_2()
        .child(
            button("delete-session-close", CLOSE, ButtonKind::Secondary, cx)
                .debug_selector(|| "delete-session-close".to_string())
                .on_click(cx.listener(|delete, _, window, cx| delete.dismiss(window, cx))),
        )
        .child(
            button(
                "delete-session-ask",
                ASK_AN_AGENT,
                ButtonKind::Secondary,
                cx,
            )
            .debug_selector(|| "delete-session-ask".to_string())
            .on_click(cx.listener(|delete, _, _, cx| delete.ask_an_agent(cx))),
        )
        .child(
            button("delete-session-again", TRY_AGAIN, ButtonKind::Primary, cx)
                .debug_selector(|| "delete-session-again".to_string())
                .on_click(cx.listener(|delete, event: &ClickEvent, window, cx| {
                    if event.click_count() == 1 {
                        delete.try_again(window, cx);
                    }
                })),
        )
}
