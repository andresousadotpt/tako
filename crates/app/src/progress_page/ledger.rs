use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, Div, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};
use gpui_component::{Icon, IconName};
use jiff::tz::TimeZone;
use tako_terminal::visible;

use super::rows::{LedgerRow, ShownRow, Skips};
use super::view::failed;
use super::{Part, ProgressPage, today};
use crate::labels::progress as labels;
use crate::parts::button::{ButtonKind, button, text_button};
use crate::parts::repo_badge::{BadgeSize, badge_unless_scratch, name_of_repo};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const ROWS_AT_FIRST: usize = 4;
const MARK: f32 = 10.;

impl ProgressPage {
    pub(super) fn ledger(&self, cx: &Context<ProgressPage>) -> Div {
        let rows = match &self.ledger {
            Part::Read(rows) => rows.as_slice(),
            Part::NotRead | Part::Failed(_) => &[],
        };
        let body: AnyElement = match &self.ledger {
            Part::NotRead => div().into_any_element(),
            Part::Failed(why) => self.cant_read_it(why, cx).into_any_element(),
            Part::Read(rows) if rows.is_empty() => nothing(cx).into_any_element(),
            Part::Read(rows) => self.table(rows, cx).into_any_element(),
        };
        div()
            .debug_selector(|| "ledger".to_string())
            .flex()
            .flex_col()
            .flex_none()
            .child(heading(rows, cx))
            .children(self.start_box(cx))
            .child(body)
    }

    fn cant_read_it(&self, why: &str, cx: &Context<ProgressPage>) -> Div {
        let again = button("list-again", labels::TRY_AGAIN, ButtonKind::Secondary, cx)
            .debug_selector(|| "list-again".to_string())
            .on_click(cx.listener(|page, _, _, cx| page.list_the_ledger(cx)));
        failed(labels::CANT_READ_THE_LEDGER, why, cx)
            .debug_selector(|| "cant-read-the-ledger".to_string())
            .child(again)
    }

    fn start_box(&self, cx: &Context<ProgressPage>) -> Option<Div> {
        let palette = cx.palette();
        let oldest = self.oldest()?;
        let name = file_name(&oldest.path);
        let start = button("start-clearing", labels::START, ButtonKind::Primary, cx)
            .debug_selector(|| "start-clearing".to_string())
            .on_click(cx.listener(|page, _, _, cx| page.start(cx)));
        Some(
            div()
                .debug_selector(|| "clear-one".to_string())
                .flex()
                .items_center()
                .gap(px(12.))
                .min_h(px(49.))
                .mb(px(10.))
                .px(px(12.))
                .rounded(px(8.))
                .border_1()
                .border_color(hsla(palette.ice_strong))
                .bg(hsla(palette.ice))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_role(TextRole::Body, cx)
                        .text_color(hsla(palette.tako_blue_text))
                        .child(labels::clear_one(&name)),
                )
                .child(start),
        )
    }

    fn table(&self, rows: &[ShownRow], cx: &Context<ProgressPage>) -> Div {
        let palette = cx.palette();
        let is_cut = rows.len() > ROWS_AT_FIRST && !self.shows_every_row;
        let shown = if is_cut { ROWS_AT_FIRST } else { rows.len() };
        let shown = rows.iter().take(shown).enumerate();
        let every = is_cut.then(|| {
            let says = labels::show_all(rows.iter().map(|shown| shown.row.items()).sum());
            let link = text_button(div().id("show-every-row"), says.clone(), cx)
                .debug_selector(|| "show-every-row".to_string())
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.tako_blue_text))
                .on_click(cx.listener(|page, _, _, cx| {
                    page.shows_every_row = true;
                    cx.notify();
                }))
                .child(says);
            div()
                .flex()
                .px(px(14.))
                .py(px(10.))
                .border_t_1()
                .border_color(hsla(palette.border))
                .child(link)
        });
        let table = div()
            .flex()
            .flex_col()
            .rounded(px(10.))
            .border_1()
            .border_color(hsla(palette.border))
            .bg(hsla(palette.background))
            .child(
                div()
                    .py(px(4.))
                    .children(shown.map(|(place, shown)| self.row(place, shown, cx))),
            )
            .children(every);
        div().flex().flex_col().gap(px(12.)).child(table).child(
            div()
                .text_role(TextRole::Small, cx)
                .text_color(hsla(palette.muted))
                .child(labels::AT_MOST_ONCE),
        )
    }

    fn row(&self, place: usize, shown: &ShownRow, cx: &Context<ProgressPage>) -> Div {
        let palette = cx.palette();
        let row = &shown.row;
        let age = if shown.is_cleared {
            labels::CLEARED.to_string()
        } else {
            labels::age(row.since_day(&TimeZone::system()), today())
        };
        let is_the_oldest = place == 0 && !shown.is_cleared;
        let age_color = if is_the_oldest {
            palette.soon
        } else {
            palette.muted
        };
        let badge = row.repo();
        let badge = badge.and_then(|repo| badge_unless_scratch(&repo.0, BadgeSize::Medium, cx));
        let name = match row {
            LedgerRow::BlackBox(black_box) => div()
                .text_role(TextRole::Mono, cx)
                .child(visible(&black_box.path)),
            LedgerRow::Skipped(skips) => div()
                .text_role(TextRole::Detail, cx)
                .child(name_of_skips(skips, cx)),
        };
        div()
            .debug_selector(move || format!("ledger-row-{place}"))
            .flex()
            .items_center()
            .gap(px(11.))
            .min_h(px(52.))
            .px(px(14.))
            .child(mark(shown, cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(3.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .children(badge)
                            .child(name.min_w_0().truncate().text_color(hsla(palette.text))),
                    )
                    .child(
                        div()
                            .text_role(TextRole::Small, cx)
                            .text_color(hsla(palette.muted))
                            .child(self.why(shown)),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .text_role(TextRole::Detail, cx)
                    .text_color(hsla(age_color))
                    .child(age),
            )
    }

    fn why(&self, shown: &ShownRow) -> String {
        let row = &shown.row;
        let is_gone = row.to_clear().is_some_and(|what| self.gone.contains(&what));
        match row {
            LedgerRow::BlackBox(_) if shown.is_cleared => labels::YOU_READ_IT.to_string(),
            LedgerRow::Skipped(_) if shown.is_cleared => labels::YOU_EXPLAINED_IT.to_string(),
            LedgerRow::BlackBox(_) if is_gone => labels::THE_CODE_IS_GONE.to_string(),
            LedgerRow::Skipped(_) if is_gone => labels::GONE_AND_WAITS.to_string(),
            LedgerRow::BlackBox(black_box) if black_box.learning_off => {
                labels::SHIPPED_WITH_LEARNING_OFF.to_string()
            }
            LedgerRow::BlackBox(black_box) => labels::arms_changed_it(black_box.times),
            LedgerRow::Skipped(skips) if skips.file().is_none() => {
                labels::WAITS_FOR_A_LEARNING_SESSION.to_string()
            }
            LedgerRow::Skipped(skips) => labels::how_you_skipped(skips.how(), skips.count()),
        }
    }
}

fn file_name(path: &str) -> String {
    visible(path.rsplit('/').next().unwrap_or(path))
}

fn name_of_skips(skips: &Skips, cx: &Context<ProgressPage>) -> String {
    let file = skips.file().map(file_name);
    let repo = skips.repo.as_ref().map(|repo| name_of_repo(repo, cx));
    labels::skipped(
        skips.question,
        skips.count(),
        file.as_deref(),
        repo.as_deref(),
    )
}

fn mark(shown: &ShownRow, cx: &Context<ProgressPage>) -> AnyElement {
    let palette = cx.palette();
    if shown.is_cleared {
        return Icon::new(IconName::Check)
            .size(px(MARK))
            .flex_none()
            .text_color(hsla(palette.success))
            .into_any_element();
    }
    let is_a_black_box = matches!(shown.row, LedgerRow::BlackBox(_));
    div()
        .flex_none()
        .size(px(MARK))
        .rounded(px(2.))
        .when(is_a_black_box, |mark| mark.bg(hsla(palette.text)))
        .when(!is_a_black_box, |mark| {
            mark.border_1().border_color(hsla(palette.muted))
        })
        .into_any_element()
}

fn heading(rows: &[ShownRow], cx: &Context<ProgressPage>) -> Div {
    let palette = cx.palette();
    let open = || rows.iter().filter(|shown| !shown.is_cleared);
    let is_a_box = |shown: &&ShownRow| matches!(shown.row, LedgerRow::BlackBox(_));
    let boxes = open().filter(is_a_box).count();
    let items: usize = open().map(|shown| shown.row.items()).sum();
    div()
        .flex()
        .items_center()
        .justify_between()
        .mb(px(10.))
        .child(
            div()
                .text_role(TextRole::SectionTitle, cx)
                .text_color(hsla(palette.text))
                .child(labels::LEDGER),
        )
        .child(
            div()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.muted))
                .child(labels::black_boxes_and_skipped(boxes, items - boxes)),
        )
}

fn nothing(cx: &Context<ProgressPage>) -> Div {
    let palette = cx.palette();
    div()
        .debug_selector(|| "nothing-waits".to_string())
        .flex()
        .flex_col()
        .gap(px(4.))
        .min_h(px(76.))
        .px(px(16.))
        .py(px(16.))
        .rounded(px(10.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.background))
        .child(
            div()
                .text_role(TextRole::Label, cx)
                .text_color(hsla(palette.text))
                .child(labels::NOTHING_WAITS),
        )
        .child(
            div()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.muted))
                .child(labels::WHAT_GOES_HERE),
        )
}
