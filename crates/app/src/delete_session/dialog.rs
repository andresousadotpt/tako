use gpui::{
    AnyElement, App, BoxShadow, ClickEvent, Context, FontWeight, Hsla, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, StatefulInteractiveElement, Styled, deferred, div,
    point, px, relative,
};

use super::question::{KEEP_SESSION, NOT_FOUND, Note, Part, Question, Row};
use super::{Asking, DeleteSession};
use crate::parts::button::{ButtonKind, button};
use crate::parts::repo_badge::{BadgeSize, repo_badge};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const WIDTH: f32 = 480.;
const LOWEST_TOP: f32 = 245. / 900.;
const PRIORITY: usize = 300;
const LONGEST_LIST: f32 = 256.;
const SHADOW_OPACITY: f32 = 0.25;

pub fn render(asking: &Asking, question: &Question, cx: &Context<DeleteSession>) -> AnyElement {
    let palette = cx.palette();
    let scrim = div()
        .id("delete-session-scrim")
        .absolute()
        .inset_0()
        .flex()
        .flex_col()
        .items_center()
        .occlude()
        .bg(hsla(palette.dim).opacity(palette.dim_alpha))
        .child(div().flex_1().max_h(relative(LOWEST_TOP)))
        .child(dialog(asking, question, cx))
        .child(div().flex_1());
    deferred(scrim).with_priority(PRIORITY).into_any_element()
}

fn dialog(asking: &Asking, question: &Question, cx: &Context<DeleteSession>) -> impl IntoElement {
    let palette = cx.palette();
    div()
        .flex_none()
        .id("delete-session-question")
        .debug_selector(|| "delete-session-question".to_string())
        .track_focus(&asking.focus)
        .on_key_down(cx.listener(|delete, event: &KeyDownEvent, window, cx| {
            if event.keystroke.key == "escape" {
                delete.keep(window, cx);
            }
        }))
        .flex()
        .flex_col()
        .gap(px(14.))
        .w(px(WIDTH))
        .px_5()
        .pt_5()
        .pb_4()
        .rounded(px(14.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.raised))
        .shadow(vec![BoxShadow {
            color: Hsla::black().opacity(palette.shadow_alpha.max(SHADOW_OPACITY)),
            offset: point(px(0.), px(24.)),
            blur_radius: px(60.),
            spread_radius: px(0.),
            inset: false,
        }])
        .text_role(TextRole::Body, cx)
        .text_color(hsla(palette.text_soft))
        .child(
            div()
                .text_size(px(15.))
                .line_height(px(18.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(hsla(palette.text))
                .child(asking.title()),
        )
        .children(question.parts.iter().enumerate().flat_map(|(index, part)| {
            let line = (index > 0).then(|| divider(cx));
            line.into_iter().chain(part_lines(index, part, cx))
        }))
        .child(
            div()
                .text_role(TextRole::Detail, cx)
                .line_height(px(18.))
                .text_color(hsla(palette.muted))
                .child(question.detail.clone()),
        )
        .child(buttons(question.confirm, cx))
}

fn divider(cx: &App) -> AnyElement {
    div()
        .flex_none()
        .h(px(1.))
        .bg(hsla(cx.palette().border))
        .into_any_element()
}

fn part_lines(index: usize, part: &Part, cx: &App) -> Vec<AnyElement> {
    let mut lines = vec![
        div().child(part.why.clone()).into_any_element(),
        rows(index, &part.rows, cx).into_any_element(),
    ];
    lines.extend(
        part.also
            .iter()
            .map(|also| div().child(*also).into_any_element()),
    );
    lines
}

fn rows(part: usize, rows: &[Row], cx: &App) -> impl IntoElement {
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
        .children(rows.iter().map(|listed| row(listed, cx)))
}

fn row(row: &Row, cx: &App) -> impl IntoElement {
    let palette = cx.palette();
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap_2()
        .h(px(32.))
        .px_3()
        .text_role(TextRole::Mono, cx)
        .text_color(hsla(palette.text))
        .child(repo_badge(&row.badge, BadgeSize::Large, cx))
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
            let (text, color) = match note {
                Note::Count(count) => (count.clone(), palette.muted),
                Note::NotFound => (NOT_FOUND.to_string(), palette.error),
            };
            div()
                .flex_none()
                .text_role(TextRole::MonoSmall, cx)
                .text_color(hsla(color))
                .child(text)
        }))
}

fn buttons(confirm: &'static str, cx: &Context<DeleteSession>) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .justify_end()
        .gap_2()
        .child(
            button("delete-session-confirm", confirm, ButtonKind::Secondary, cx)
                .debug_selector(|| "delete-session-confirm".to_string())
                .text_color(hsla(cx.palette().error))
                .on_click(cx.listener(|delete, event: &ClickEvent, window, cx| {
                    if event.click_count() == 1 {
                        delete.confirm(window, cx);
                    }
                })),
        )
        .child(
            button("delete-session-keep", KEEP_SESSION, ButtonKind::Primary, cx)
                .debug_selector(|| "delete-session-keep".to_string())
                .on_click(cx.listener(|delete, _, window, cx| delete.keep(window, cx))),
        )
}
