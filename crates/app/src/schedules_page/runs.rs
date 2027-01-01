use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Context, Div, InteractiveElement, IntoElement, ParentElement, SharedString,
    Stateful, StatefulInteractiveElement, Styled, div, px,
};
use tako_protocol::ask::ErrorSource;
use tako_protocol::schedule::{RUNS_IN_A_ROW, RunOutcome, Schedule, ScheduleLog, ScheduleRun};

use super::ask::about_a_run;
use super::opened::{Log, Opened};
use super::{SchedulesPage, labels};
use crate::labels::earlier_lines;
use crate::parts::button::{NamedButton, is_a_stop_for_tab, text_button};
use crate::parts::error_line::{ask_button, error_box};
use crate::parts::working::working;
use crate::pull_requests::draw::note;
use crate::theme::palette::Color;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const ROW_HEIGHT: f32 = 29.;
const MARK_WIDTH: f32 = 14.;
const CORNER: f32 = 7.;
const LINE: f32 = 18.;
const TALLEST_LOG: f32 = 18. * LINE;

impl SchedulesPage {
    pub(super) fn runs_of(&self, schedule: &Schedule, cx: &Context<SchedulesPage>) -> Option<Div> {
        let opened = self.opened.as_ref();
        let opened = opened.filter(|opened| opened.schedule == schedule.id)?;
        let runs = div().flex().flex_col().gap(px(10.));
        if opened.runs.is_empty() {
            return Some(runs.child(self.no_runs_yet(schedule, cx)));
        }
        let shown_run = opened.shown_run();
        let failure = shown_run
            .filter(|run| run.outcome.has_failed())
            .map(|run| self.failure_of(schedule, run, opened, cx));
        Some(runs.child(self.run_list(opened, cx)).children(failure))
    }

    fn no_runs_yet(&self, schedule: &Schedule, cx: &App) -> Div {
        let text = match &schedule.next {
            Some(next) => labels::the_first_one_is(next, &self.now()),
            None => labels::NO_RUNS_YET.to_string(),
        };
        run_box(cx)
            .debug_selector(|| "no-runs-yet".to_string())
            .px(px(11.))
            .py(px(9.))
            .child(note(text, cx.palette().muted, cx))
    }

    fn run_list(&self, opened: &Opened, cx: &Context<SchedulesPage>) -> Div {
        let most = if opened.shows_all {
            opened.runs.len()
        } else {
            RUNS_IN_A_ROW
        };
        let shown = opened.shown_run().map(|run| &run.id);
        let hidden = opened.runs.len() > most;
        let rows = opened.runs.iter().take(most).enumerate();
        let rows = rows.flat_map(|(place, run)| {
            let is_shown = shown == Some(&run.id);
            let has_a_line = place == 0 && !is_shown && opened.runs.len() > 1;
            let log = opened.log_of(&run.id).filter(|_| is_shown);
            let log = log.filter(|log| !log.is_empty());
            let is_last = !hidden && place + 1 == opened.runs.len();
            let row = self
                .run_row(place, run, is_shown, cx)
                .when(is_last && log.is_none(), |row| row.rounded_b(px(CORNER)))
                .when(has_a_line, |row| {
                    row.border_b_1().border_color(hsla(cx.palette().border))
                });
            let log = log.map(|log| {
                log_box(log, opened, cx)
                    .when(is_last, |log| log.rounded_b(px(CORNER)))
                    .into_any_element()
            });
            [Some(row.into_any_element()), log]
        });
        let all = hidden.then(|| {
            text_button(div().id("show-all-runs"), labels::SHOW_ALL_RUNS, cx)
                .debug_selector(|| "show-all-runs".to_string())
                .px(px(11.))
                .py(px(7.))
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(cx.palette().muted))
                .on_click(cx.listener(|page, _, _, cx| page.show_all_runs(cx)))
                .child(labels::show_all(opened.runs.len()))
        });
        run_box(cx)
            .debug_selector(|| "runs".to_string())
            .children(rows.flatten())
            .children(all)
    }

    fn run_row(
        &self,
        place: usize,
        run: &ScheduleRun,
        is_shown: bool,
        cx: &Context<SchedulesPage>,
    ) -> Stateful<Div> {
        let palette = cx.palette();
        let now = self.now();
        let has_failed = run.outcome.has_failed();
        let end_color = if has_failed && is_shown {
            palette.error
        } else {
            palette.muted
        };
        let started = labels::started(&run.started, &now);
        let fill = hsla(palette.fill);
        let id = run.id.clone();
        let about = labels::about_the_run(run, &now)
            .map(|about| note(about, palette.muted, cx).truncate().min_w_0());
        let end = labels::how_it_ended(run, &now).map(|end| {
            div()
                .flex_none()
                .text_role(TextRole::MonoSmall, cx)
                .text_color(hsla(end_color))
                .child(end)
        });
        is_a_stop_for_tab(div().id(("run", place)).button_named(started.clone()))
            .debug_selector(move || format!("run-{place}"))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(9.))
            .h(px(ROW_HEIGHT))
            .px(px(8.))
            .map(|row| match (&run.outcome, is_shown) {
                (RunOutcome::Running, _) => row.bg(hsla(palette.ice)),
                (_, true) if has_failed => row.bg(hsla(palette.error_box)),
                _ => row,
            })
            .when(place == 0, |row| row.rounded_t(px(CORNER)))
            .cursor_pointer()
            .focus_visible(move |style| style.bg(fill))
            .on_click(cx.listener(move |page, _, _, cx| page.pick_the_run(id.clone(), cx)))
            .child(mark(run, cx))
            .child(
                div()
                    .flex_none()
                    .text_role(TextRole::Detail, cx)
                    .text_color(hsla(palette.text))
                    .child(started),
            )
            .child(div().flex().flex_1().min_w_0().pl(px(7.)).children(about))
            .children(end)
    }

    fn failure_of(
        &self,
        schedule: &Schedule,
        run: &ScheduleRun,
        opened: &Opened,
        cx: &Context<SchedulesPage>,
    ) -> Div {
        let why = labels::why_it_failed(run, opened.log_text(&run.id));
        let ask = about_a_run(schedule, run, why.clone(), &self.now());
        let text = labels::failed_on(run, &why, &self.now());
        let ask_error = self.ask_error_about(&ErrorSource::Schedule {
            schedule: schedule.id.clone(),
            run: run.id.clone(),
        });
        let page = cx.entity();
        let on_ask = Rc::new(move |_: &_, _: &mut _, cx: &mut App| {
            let ask = ask.clone();
            page.update(cx, |_, cx| cx.emit(ask));
        });
        let text = div()
            .flex()
            .flex_col()
            .gap(px(3.))
            .child(text)
            .children(ask_error);
        error_box(text, vec![ask_button("ask-about-the-run", on_ask, cx)], cx)
            .debug_selector(|| "failed-run".to_string())
    }
}

fn run_box(cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .flex_col()
        .rounded(px(8.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.background))
}

fn mark(run: &ScheduleRun, cx: &App) -> Div {
    let palette = cx.palette();
    let sign = |sign: &'static str, color: Color| {
        div()
            .text_role(TextRole::Button, cx)
            .text_color(hsla(color))
            .child(sign)
            .into_any_element()
    };
    let shown: AnyElement = match run.outcome {
        RunOutcome::Running => working(cx).into_any_element(),
        RunOutcome::Exited { code: 0 } => sign("✓", palette.success),
        RunOutcome::Exited { .. } | RunOutcome::Failed { .. } => sign("✕", palette.error),
        RunOutcome::Stopped | RunOutcome::Skipped { .. } => sign("–", palette.muted),
    };
    div()
        .flex()
        .flex_none()
        .justify_center()
        .w(px(MARK_WIDTH))
        .child(shown)
}

fn log_box(log: &Log, opened: &Opened, cx: &App) -> Stateful<Div> {
    let palette = cx.palette();
    let line = |text: String, color: Color| {
        div()
            .text_role(TextRole::MonoSmall, cx)
            .line_height(px(LINE))
            .text_color(hsla(color))
            .child(text)
    };
    let (earlier, text) = match &log.read {
        Ok(read) => (
            lines_in_the_file(read, cx),
            read.text.trim_end().to_string(),
        ),
        Err(error) => (None, error.clone()),
    };
    div()
        .id("run-log")
        .debug_selector(|| "run-log".to_string())
        .flex()
        .flex_col()
        .flex_none()
        .max_h(px(TALLEST_LOG))
        .overflow_y_scroll()
        .track_scroll(&opened.scroll)
        .px(px(10.))
        .py(px(7.))
        .bg(hsla(palette.log_box))
        .children(earlier)
        .child(line(text, palette.log_text))
}

fn lines_in_the_file(log: &ScheduleLog, cx: &App) -> Option<Stateful<Div>> {
    let hidden = Some(log.earlier_lines).filter(|hidden| *hidden > 0)?;
    let path = log.path.clone();
    let label = SharedString::from(earlier_lines(hidden));
    let link = text_button(div().id("open-the-log"), label.clone(), cx)
        .debug_selector(|| "open-the-log".to_string())
        .flex_none()
        .text_role(TextRole::MonoSmall, cx)
        .line_height(px(LINE))
        .text_color(hsla(cx.palette().log_muted))
        .on_click(move |_, _, cx| cx.open_with_system(&path))
        .child(label);
    Some(link)
}
