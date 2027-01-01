use gpui::prelude::FluentBuilder;
use gpui::{
    App, Context, Div, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use tako_protocol::schedule::{Schedule, ScheduleList, SchedulesToReview};
use tako_protocol::storage::RepoId;

use super::groups::{Group, groups};
use super::row::Width;
use super::{SchedulesPage, labels};
use crate::arms_page::not_trusted::ReviewTheRepo;
use crate::labels::REVIEW;
use crate::pull_requests::draw::{main_button, note, other_button};
use crate::session_view::is_narrow;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const PADDING: f32 = 32.;
const EMPTY_HEIGHT: f32 = 150.;

impl Render for SchedulesPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<SchedulesPage>) -> impl IntoElement {
        let width = if is_narrow(window) {
            Width::Narrow
        } else {
            Width::Wide
        };
        let content = match (&self.cant_list, &self.list) {
            (Some(why), _) => Some(self.cant_list_box(why, cx)),
            (None, Some(list)) => Some(self.content(list, width, cx)),
            (None, None) => None,
        };
        div()
            .id("schedules-page")
            .debug_selector(|| "schedules-page".to_string())
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .pt(px(28.))
            .px(px(PADDING))
            .pb(px(PADDING))
            .child(head(cx))
            .children(content.map(|content| content.flex_none().mt(px(23.))))
            .children(self.form_dialog(window, cx))
            .children(self.delete_question(window, cx))
    }
}

fn head(cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .flex_col()
        .flex_none()
        .gap(px(9.))
        .child(
            div()
                .text_role(TextRole::Title, cx)
                .text_color(hsla(palette.text))
                .child(labels::TITLE),
        )
        .child(
            div()
                .text_role(TextRole::Body, cx)
                .text_color(hsla(palette.muted))
                .child(labels::WHAT_IT_IS),
        )
}

fn list_box(cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .rounded(px(10.))
        .border_1()
        .border_color(hsla(cx.palette().border))
}

impl SchedulesPage {
    fn content(&self, list: &ScheduleList, width: Width, cx: &Context<SchedulesPage>) -> Div {
        let reviews = list.not_trusted.iter();
        let reviews = reviews.map(|repo| self.review_row(repo, cx));
        if list.schedules.is_empty() {
            return div()
                .flex()
                .flex_col()
                .gap(px(16.))
                .child(no_schedules_yet(cx))
                .children(reviews);
        }
        let groups = groups(list);
        let groups = groups.iter().map(|group| self.group(group, width, cx));
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(self.count_and_button(list.schedules.len(), cx))
                    .children(groups),
            )
            .children(reviews)
            .child(
                note(labels::UNDER_THE_LIST, cx.palette().muted, cx)
                    .debug_selector(|| "under-the-schedules".to_string()),
            )
    }

    fn count_and_button(&self, schedules: usize, cx: &Context<SchedulesPage>) -> Div {
        let new = other_button("new-schedule", labels::PLUS_SCHEDULE, cx)
            .on_click(cx.listener(|page, _, window, cx| page.open_the_form(window, cx)));
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_role(TextRole::Heading, cx)
                    .text_color(hsla(cx.palette().text))
                    .child(labels::count(schedules)),
            )
            .child(new)
    }

    fn group(&self, group: &Group, width: Width, cx: &Context<SchedulesPage>) -> Div {
        let last = group.schedules.len() - 1;
        let rows = group.schedules.iter().enumerate();
        let rows = rows.map(|(place, schedule)| {
            self.row(schedule, width, cx)
                .when(place == 0, |row| row.rounded_t(px(9.)))
                .when(place == last, |row| row.rounded_b(px(9.)))
                .when(place != last, |row| {
                    row.border_b_1().border_color(hsla(cx.palette().border))
                })
        });
        let rows = list_box(cx).children(rows);
        let Some(repo) = group.repo else {
            return rows;
        };
        let has_one_off = group.schedules.iter().any(|schedule| !schedule.on);
        let warning = has_one_off.then(|| {
            note(labels::READ_IT_FIRST, cx.palette().muted, cx)
                .debug_selector(|| "read-it-first".to_string())
        });
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .mt(px(8.))
            .child(self.repo_heading(repo, cx))
            .child(rows)
            .children(warning)
    }

    fn repo_heading(&self, repo: &RepoId, cx: &Context<SchedulesPage>) -> Div {
        let palette = cx.palette();
        let selector = format!("schedules-of-{repo}");
        div()
            .debug_selector(move || selector)
            .flex()
            .items_baseline()
            .gap(px(8.))
            .child(
                div()
                    .text_role(TextRole::Button, cx)
                    .text_color(hsla(palette.label))
                    .child(self.name_of(repo, cx)),
            )
            .child(note(labels::SHARED, palette.faint, cx))
    }

    fn review_row(&self, repo: &SchedulesToReview, cx: &Context<SchedulesPage>) -> Div {
        let palette = cx.palette();
        let selector = format!("review-{}", repo.repo);
        let session = self
            .connection
            .read(cx)
            .session_in(&repo.folder)
            .map(|summary| summary.session.clone());
        let review = session.map(|session| {
            let asked = ReviewTheRepo {
                session,
                folder: repo.folder.clone(),
            };
            main_button("review-the-repo", REVIEW, cx)
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(asked.clone())))
        });
        let name = self.name_of(&repo.repo, cx);
        list_box(cx)
            .debug_selector(move || selector)
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .px(px(15.))
            .py(px(12.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_role(TextRole::Label, cx)
                            .text_color(hsla(palette.text))
                            .child(labels::repo_has(&name, repo.count)),
                    )
                    .child(note(labels::OFF_UNTIL_YOU_TRUST, palette.muted, cx)),
            )
            .children(review)
    }
}

fn no_schedules_yet(cx: &Context<SchedulesPage>) -> Div {
    let palette = cx.palette();
    let new = main_button("new-schedule", labels::NEW_SCHEDULE, cx)
        .on_click(cx.listener(|page, _, window, cx| page.open_the_form(window, cx)));
    let what_one_does = labels::WHAT_ONE_DOES.map(|line| note(line, palette.muted, cx));
    list_box(cx)
        .debug_selector(|| "no-schedules-yet".to_string())
        .items_center()
        .justify_center()
        .min_h(px(EMPTY_HEIGHT))
        .p_4()
        .text_center()
        .child(
            div()
                .text_role(TextRole::Label, cx)
                .text_color(hsla(palette.text))
                .child(labels::NONE_YET),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(3.))
                .mt(px(7.))
                .children(what_one_does),
        )
        .child(new.mt(px(10.)))
}

pub(super) fn title_color(schedule: &Schedule, cx: &App) -> gpui::Hsla {
    let palette = cx.palette();
    hsla(if schedule.on {
        palette.text
    } else {
        palette.muted
    })
}
