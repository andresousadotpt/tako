use gpui::prelude::FluentBuilder;
use gpui::{
    Anchor, AnyElement, App, Context, Div, ElementId, InteractiveElement, IntoElement,
    ParentElement, SharedString, Stateful, StatefulInteractiveElement, Styled, div, px,
};
use tako_protocol::schedule::{RunOutcome, Schedule, ScheduleContent, ScheduleFields};

use super::view::title_color;
use super::{SchedulesPage, labels};
use crate::parts::button::{NamedButton, is_a_stop_for_tab, text_button};
use crate::parts::menu::{opens_a_menu, under_the_control};
use crate::parts::toggle::toggle;
use crate::pull_requests::draw::note;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const SIDE: f32 = 14.;
const DOT: f32 = 7.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Width {
    Wide,
    Narrow,
}

impl SchedulesPage {
    pub(super) fn row(
        &self,
        schedule: &Schedule,
        width: Width,
        cx: &Context<SchedulesPage>,
    ) -> Div {
        let fields = match &schedule.content {
            ScheduleContent::Fields(fields) => fields,
            ScheduleContent::Error(error) => {
                return div().p(px(SIDE)).child(self.cant_read_box(error, cx));
            }
        };
        let is_opened = self.is_opened(&schedule.id);
        let selector = format!("schedule-{}", schedule.id.name);
        let trouble = self.trouble.as_ref();
        let trouble = trouble
            .filter(|(of, _)| *of == schedule.id)
            .map(|(_, why)| {
                note(why.clone(), cx.palette().error, cx)
                    .debug_selector(|| "schedule-trouble".to_string())
            });
        div()
            .debug_selector(move || selector)
            .flex()
            .flex_col()
            .when(is_opened, |row| row.bg(hsla(cx.palette().subtle)))
            .child(self.head_of(schedule, fields, width, cx))
            .children(trouble.map(|trouble| trouble.px(px(SIDE)).pb(px(SIDE))))
            .children(
                self.runs_of(schedule, cx)
                    .map(|runs| runs.px(px(SIDE)).pb(px(SIDE))),
            )
    }

    fn head_of(
        &self,
        schedule: &Schedule,
        fields: &ScheduleFields,
        width: Width,
        cx: &Context<SchedulesPage>,
    ) -> Div {
        let id = schedule.id.clone();
        let is_opened = self.is_opened(&id);
        let fill = hsla(cx.palette().fill);
        let title = labels::title(&id);
        let (dots, controls) = (dots(schedule, cx), self.controls(schedule, cx));
        let name = element_id("open", schedule);
        let selector = name.clone();
        let text = is_a_stop_for_tab(div().id(ElementId::Name(name)).button_named(title.clone()))
            .debug_selector(move || selector.to_string())
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .py(px(12.))
            .pl(px(SIDE))
            .rounded(px(9.))
            .cursor_pointer()
            .focus_visible(move |style| style.bg(fill))
            .on_click(cx.listener(move |page, _, _, cx| page.toggle_the_row(id.clone(), cx)))
            .child(title_and_what(
                schedule, title, fields, width, is_opened, cx,
            ));
        let row = div().flex().items_center().pr(px(SIDE));
        match width {
            Width::Wide => row.child(text.child(dots)).child(controls.pl(px(12.))),
            Width::Narrow => row.child(text).child(
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .items_end()
                    .gap(px(7.))
                    .child(controls)
                    .child(dots),
            ),
        }
    }

    fn controls(&self, schedule: &Schedule, cx: &Context<SchedulesPage>) -> Div {
        let is_opened = self.is_opened(&schedule.id);
        let has_more =
            is_opened && (!schedule.is_running() || self.shows_the_menu_of(&schedule.id));
        let first = if is_opened {
            self.run_or_stop(schedule, cx).into_any_element()
        } else {
            self.what_is_next(schedule, cx)
        };
        let controls = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(12.))
            .child(first)
            .children(has_more.then(|| self.more_button(schedule, cx)));
        controls.children(
            schedule
                .id
                .repo
                .is_some()
                .then(|| self.switch(schedule, cx)),
        )
    }

    fn what_is_next(&self, schedule: &Schedule, cx: &App) -> AnyElement {
        let palette = cx.palette();
        let (text, color) = match &schedule.next {
            _ if !schedule.on => (labels::OFF.to_string(), palette.muted),
            Some(next) => (labels::next(next, &self.now()), palette.faint),
            None => return div().into_any_element(),
        };
        div()
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(color))
            .child(text)
            .into_any_element()
    }

    fn run_or_stop(&self, schedule: &Schedule, cx: &Context<SchedulesPage>) -> Stateful<Div> {
        let id = schedule.id.clone();
        let palette = cx.palette();
        let (name, label, color) = if schedule.is_running() {
            ("stop-the-run", labels::STOP, palette.error)
        } else {
            ("run-now", labels::RUN_NOW, palette.tako_blue_text)
        };
        let is_running = schedule.is_running();
        text_button(div().id(name), label, cx)
            .debug_selector(move || name.to_string())
            .text_role(TextRole::Button, cx)
            .text_color(hsla(color))
            .on_click(cx.listener(move |page, _, _, cx| {
                if is_running {
                    page.stop(id.clone(), cx);
                } else {
                    page.run_now(id.clone(), cx);
                }
            }))
            .child(label)
    }

    fn more_button(&self, schedule: &Schedule, cx: &Context<SchedulesPage>) -> Div {
        let id = schedule.id.clone();
        let button = text_button(div().id("more"), labels::MORE_ABOUT_IT, cx)
            .debug_selector(|| "schedule-more".to_string())
            .text_role(TextRole::Button, cx)
            .text_color(hsla(cx.palette().muted))
            .child(labels::MORE);
        let open = cx.listener(move |page, _, window, cx| {
            page.open_the_menu(id.clone(), window, cx);
        });
        let close = cx.listener(|page, _, window, cx| {
            page.close_the_menu(window, cx);
        });
        let menu = self.menu_of(schedule, cx);
        div()
            .relative()
            .child(opens_a_menu(button, menu.is_some(), open, close))
            .children(menu.map(|menu| under_the_control(menu, Anchor::TopRight)))
    }

    fn switch(&self, schedule: &Schedule, cx: &Context<SchedulesPage>) -> Div {
        let id = schedule.id.clone();
        let selector = element_id("turn", schedule);
        let switch = toggle(ElementId::Name(selector.clone()), schedule.on, cx)
            .on_click(cx.listener(move |page, on: &bool, _, cx| page.turn(id.clone(), *on, cx)));
        div()
            .debug_selector(move || selector.to_string())
            .flex_none()
            .child(switch)
    }
}

fn element_id(what: &str, schedule: &Schedule) -> SharedString {
    let name = &schedule.id.name;
    match &schedule.id.repo {
        Some(repo) => format!("{what}-{repo}/{name}").into(),
        None => format!("{what}-{name}").into(),
    }
}

fn title_and_what(
    schedule: &Schedule,
    title: String,
    fields: &ScheduleFields,
    width: Width,
    is_opened: bool,
    cx: &App,
) -> Div {
    let command = (width == Width::Wide).then(|| labels::first_line(&fields.run));
    let line = (is_opened && fields.when != fields.cron).then(|| fields.cron.clone());
    let what: Vec<String> = command
        .into_iter()
        .chain([fields.when.clone()])
        .chain(line.filter(|_| width == Width::Wide))
        .collect();
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap(px(4.))
        .child(
            div()
                .truncate()
                .text_role(TextRole::Label, cx)
                .text_color(title_color(schedule, cx))
                .child(title),
        )
        .child(
            div()
                .truncate()
                .text_role(TextRole::Small, cx)
                .text_color(hsla(cx.palette().muted))
                .child(what.join(" · ")),
        )
}

fn dots(schedule: &Schedule, cx: &App) -> Div {
    let palette = cx.palette();
    let dots = schedule.last_runs.iter().rev().filter_map(|run| {
        let color = match run.outcome {
            RunOutcome::Exited { code: 0 } => palette.success,
            RunOutcome::Exited { .. } | RunOutcome::Failed { .. } => palette.error,
            RunOutcome::Skipped { .. } => palette.soon,
            RunOutcome::Running => return None,
            RunOutcome::Stopped => palette.faint,
        };
        Some(div().size(px(DOT)).rounded_full().bg(hsla(color)))
    });
    let selector = format!("dots-of-{}", schedule.id.name);
    div()
        .debug_selector(move || selector)
        .flex()
        .flex_none()
        .gap(px(2.))
        .children(dots)
}
