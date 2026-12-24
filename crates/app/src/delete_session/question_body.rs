use gpui::{
    AnyElement, App, ClickEvent, Context, Div, InteractiveElement, IntoElement, ParentElement,
    Stateful, StatefulInteractiveElement, Styled, div, px,
};

use super::DeleteSession;
use super::dialog::{Dialog, detail};
use super::question::{KEEP_SESSION, NOT_FOUND, Note, Part, Question, QuestionKind, Row, title};
use crate::parts::button::{ButtonKind, button};
use crate::parts::dialog::title_line;
use crate::parts::repo_badge::{BadgeSize, repo_badge};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

struct Look {
    width: f32,
    gap: f32,
    over_buttons: f32,
    row_height: f32,
    badge: BadgeSize,
    has_lines: bool,
}

impl QuestionKind {
    fn look(self) -> Look {
        match self {
            QuestionKind::LoseWork => Look {
                width: 480.,
                gap: 14.,
                over_buttons: 0.,
                row_height: 32.,
                badge: BadgeSize::Large,
                has_lines: false,
            },
            QuestionKind::StopTerminals => Look {
                width: 460.,
                gap: 12.,
                over_buttons: 6.,
                row_height: 34.,
                badge: BadgeSize::Medium,
                has_lines: true,
            },
        }
    }
}

const LONGEST_LIST: f32 = 256.;

pub fn dialog(session: &str, question: &Question, cx: &Context<DeleteSession>) -> Dialog {
    let look = question.kind.look();
    let parts = question.parts.iter().enumerate().flat_map(|(index, part)| {
        let line = (index > 0).then(|| divider(cx));
        line.into_iter().chain(part_lines(index, part, &look, cx))
    });
    let content = [title_line(cx).child(title(session)).into_any_element()]
        .into_iter()
        .chain(parts)
        .chain([
            detail(question.detail.clone(), cx).into_any_element(),
            buttons(question, cx)
                .mt(px(look.over_buttons))
                .into_any_element(),
        ])
        .collect();
    Dialog {
        id: "delete-session-question",
        width: look.width,
        gap: look.gap,
        content,
    }
}

fn divider(cx: &App) -> AnyElement {
    div()
        .flex_none()
        .h(px(1.))
        .bg(hsla(cx.palette().border))
        .into_any_element()
}

fn part_lines(index: usize, part: &Part, look: &Look, cx: &App) -> Vec<AnyElement> {
    let mut lines = vec![
        div().child(part.why.clone()).into_any_element(),
        rows(index, &part.rows, look, cx).into_any_element(),
    ];
    lines.extend(
        part.also
            .iter()
            .map(|also| div().child(*also).into_any_element()),
    );
    lines
}

fn rows(part: usize, rows: &[Row], look: &Look, cx: &App) -> impl IntoElement {
    let palette = cx.palette();
    div()
        .id(("delete-session-rows", part))
        .flex()
        .flex_col()
        .max_h(px(LONGEST_LIST))
        .overflow_y_scroll()
        .rounded(px(8.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.background))
        .children(rows.iter().enumerate().map(|(index, listed)| {
            let row = row(listed, look, cx);
            if look.has_lines && index > 0 {
                row.border_t_1().border_color(hsla(palette.border))
            } else {
                row
            }
        }))
}

pub fn listed(listed: &[Row], cx: &App) -> Div {
    let palette = cx.palette();
    let look = QuestionKind::LoseWork.look();
    div()
        .rounded(px(8.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.background))
        .children(listed.iter().map(|listed| row(listed, &look, cx)))
}

fn row(row: &Row, look: &Look, cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap_2()
        .h(px(look.row_height))
        .px_3()
        .text_role(TextRole::Mono, cx)
        .text_color(hsla(palette.text))
        .child(repo_badge(&row.badge, look.badge, cx))
        .child(
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .child(div().min_w_0().truncate().child(row.path.clone()))
                .children(row.more.clone().map(|more| {
                    div()
                        .flex_none()
                        .whitespace_nowrap()
                        .child(format!("\u{a0}{more}"))
                })),
        )
        .children(row.note.as_ref().map(|note| {
            let (text, color, role) = match note {
                Note::Count(count) => (count.clone(), palette.muted, TextRole::MonoSmall),
                Note::Folder(name) => (name.clone(), palette.muted, TextRole::Detail),
                Note::NotFound => (NOT_FOUND.to_string(), palette.error, TextRole::MonoSmall),
            };
            div()
                .flex_none()
                .text_role(role, cx)
                .text_color(hsla(color))
                .child(text)
        }))
}

fn buttons(question: &Question, cx: &Context<DeleteSession>) -> Div {
    let row = div().flex().items_center().justify_end().gap_2();
    match question.kind {
        QuestionKind::LoseWork => row
            .child(
                confirm_button(question.confirm, ButtonKind::Secondary, cx)
                    .text_color(hsla(cx.palette().error)),
            )
            .child(keep_button(ButtonKind::Primary, cx)),
        QuestionKind::StopTerminals => row
            .child(keep_button(ButtonKind::Secondary, cx))
            .child(confirm_button(question.confirm, ButtonKind::Danger, cx)),
    }
}

fn confirm_button(
    label: &'static str,
    kind: ButtonKind,
    cx: &Context<DeleteSession>,
) -> Stateful<Div> {
    button("delete-session-confirm", label, kind, cx)
        .debug_selector(|| "delete-session-confirm".to_string())
        .on_click(cx.listener(|delete, event: &ClickEvent, window, cx| {
            if event.click_count() == 1 {
                delete.confirm(window, cx);
            }
        }))
}

fn keep_button(kind: ButtonKind, cx: &Context<DeleteSession>) -> Stateful<Div> {
    button("delete-session-keep", KEEP_SESSION, kind, cx)
        .debug_selector(|| "delete-session-keep".to_string())
        .on_click(cx.listener(|delete, _, window, cx| delete.dismiss(window, cx)))
}
