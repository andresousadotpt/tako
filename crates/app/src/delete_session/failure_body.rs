use gpui::{
    App, ClickEvent, Context, Div, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};

use super::dialog::{Dialog, detail};
use super::failure::{BusyArm, Shown, title};
use super::{DeleteSession, Failed};
use crate::parts::button::{ButtonKind, button};
use crate::parts::error_line::ASK_AN_AGENT;
use crate::parts::failure::{output_box, red_title};
use crate::parts::repo_badge::{BadgeSize, badge_unless_scratch};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const CLOSE: &str = "Close";
const TRY_AGAIN: &str = "Try again";

pub fn dialog(failed: &Failed, cx: &Context<DeleteSession>) -> Dialog {
    let failure = &failed.failure;
    let (shown, after) = match &failure.shown {
        Shown::Output { command, output } => (
            output_box("delete-session-output", command.as_deref(), output, cx).into_any_element(),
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
        red_title(title(&failed.named.title), cx).into_any_element(),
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
        .children(badge_unless_scratch(&arm.badge, BadgeSize::Large, cx))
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
