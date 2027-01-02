use gpui::{Context, ScrollHandle};
use tako_protocol::CallError;
use tako_protocol::notifier::NotificationButton;
use tako_protocol::schedule::{
    RunId, RunOutcome, ScheduleId, ScheduleLog, ScheduleRun, ScheduleRunParams, ScheduleRuns,
};

use super::ask::about_a_run;
use super::labels::why_it_failed;
use super::{SchedulesPage, run_of};

pub(super) struct Opened {
    pub schedule: ScheduleId,
    pub runs: Vec<ScheduleRun>,
    pub shows_all: bool,
    pub log: Option<Log>,
    pub scroll: ScrollHandle,
    pub button: Option<NotificationButton>,
    shown: ShownRun,
}

pub(super) struct Log {
    pub run: RunId,
    pub read: Result<ScheduleLog, String>,
}

impl Log {
    pub fn is_empty(&self) -> bool {
        let read = self.read.as_ref();
        read.is_ok_and(|read| read.earlier_lines == 0 && read.text.trim().is_empty())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ShownRun {
    NewestThatMatters,
    One(RunId),
    Nothing,
}

impl Opened {
    pub(super) fn new(schedule: ScheduleId, runs: Vec<ScheduleRun>) -> Opened {
        Opened {
            schedule,
            runs,
            shows_all: false,
            log: None,
            scroll: ScrollHandle::new(),
            button: None,
            shown: ShownRun::NewestThatMatters,
        }
    }

    fn pick_the_newest(&mut self) {
        let newest = self.runs.first();
        let matters =
            |run: &&ScheduleRun| run.outcome == RunOutcome::Running || run.outcome.has_failed();
        if self.shown == ShownRun::NewestThatMatters
            && let Some(run) = newest.filter(matters)
        {
            self.shown = ShownRun::One(run.id.clone());
        }
    }

    pub fn shown_run(&self) -> Option<&ScheduleRun> {
        let ShownRun::One(shown) = &self.shown else {
            return None;
        };
        self.runs.iter().find(|run| run.id == *shown)
    }

    pub fn log_of(&self, run: &RunId) -> Option<&Log> {
        self.log.as_ref().filter(|log| log.run == *run)
    }

    pub fn log_text(&self, run: &RunId) -> &str {
        let log = self.log_of(run).and_then(|log| log.read.as_ref().ok());
        log.map_or("", |log| &log.text)
    }
}

impl SchedulesPage {
    pub(super) fn toggle_the_row(&mut self, schedule: ScheduleId, cx: &mut Context<SchedulesPage>) {
        if self.is_opened(&schedule) {
            self.close_the_row(cx);
        } else {
            self.open_the_row(schedule, cx);
        }
    }

    pub(super) fn is_opened(&self, schedule: &ScheduleId) -> bool {
        let opened = self.opened.as_ref();
        opened.is_some_and(|opened| opened.schedule == *schedule)
    }

    pub(super) fn open_the_row(&mut self, schedule: ScheduleId, cx: &mut Context<SchedulesPage>) {
        if self.is_opened(&schedule) {
            return;
        }
        self.close_the_row(cx);
        let runs = self.schedule(&schedule).map(|own| own.last_runs.clone());
        self.opened = Some(Opened::new(schedule, runs.unwrap_or_default()));
        self.refresh_the_open_row(cx);
        cx.notify();
    }

    pub(super) fn close_the_row(&mut self, cx: &mut Context<SchedulesPage>) {
        self.leave_the_run(cx);
        self.opened = None;
        self.trouble = None;
        cx.notify();
    }

    fn leave_the_run(&self, cx: &mut Context<SchedulesPage>) {
        let Some(opened) = &self.opened else {
            return;
        };
        let new_failure = opened
            .shown_run()
            .filter(|run| run.outcome.has_failed() && !run.seen);
        if let Some(run) = new_failure {
            let saw = run_of(&opened.schedule, &run.id);
            self.connection
                .update(cx, |connection, cx| connection.saw_schedule_run(saw, cx))
                .detach();
        }
    }

    pub(super) fn show_the_run(&mut self, schedule: &ScheduleId, run: RunId) {
        let opened = self.opened.as_mut();
        if let Some(opened) = opened.filter(|opened| opened.schedule == *schedule) {
            opened.shown = ShownRun::One(run);
        }
    }

    pub(super) fn show_all_runs(&mut self, cx: &mut Context<SchedulesPage>) {
        if let Some(opened) = &mut self.opened {
            opened.shows_all = true;
        }
        cx.notify();
    }

    pub(super) fn pick_the_run(&mut self, run: RunId, cx: &mut Context<SchedulesPage>) {
        self.leave_the_run(cx);
        let Some(opened) = &mut self.opened else {
            return;
        };
        opened.shown = match &opened.shown {
            ShownRun::One(shown) if *shown == run => ShownRun::Nothing,
            _ => ShownRun::One(run),
        };
        opened.log = None;
        self.read_the_log(cx);
        cx.notify();
    }

    pub(super) fn refresh_the_open_row(&mut self, cx: &mut Context<SchedulesPage>) {
        let Some(opened) = &self.opened else {
            return;
        };
        let schedule = opened.schedule.clone();
        if self.schedule(&schedule).is_none() {
            self.opened = None;
            return;
        }
        let listing = self.connection.update(cx, |connection, cx| {
            connection.list_schedule_runs(schedule.clone(), cx)
        });
        self.reading_runs = cx.spawn(async move |page, cx| {
            let listed = listing.await;
            page.update(cx, |page, cx| page.runs_listed(&schedule, listed, cx))
                .ok();
        });
        if self.shows_a_working_run() {
            self.tick_while_it_runs(cx);
        }
    }

    fn runs_listed(
        &mut self,
        schedule: &ScheduleId,
        listed: Result<ScheduleRuns, CallError>,
        cx: &mut Context<SchedulesPage>,
    ) {
        let opened = self.opened.as_mut();
        let Some(opened) = opened.filter(|opened| opened.schedule == *schedule) else {
            return;
        };
        match listed {
            Ok(listed) => opened.runs = listed.runs,
            Err(error) => tracing::warn!(%error, "can't list the runs of a schedule"),
        }
        opened.pick_the_newest();
        self.read_the_log(cx);
        cx.notify();
    }

    pub(super) fn heard(&mut self, run: &ScheduleRunParams, cx: &mut Context<SchedulesPage>) {
        let shown = self.opened.as_ref().and_then(|opened| {
            let shown = opened.shown_run()?;
            Some(run_of(&opened.schedule, &shown.id))
        });
        if shown.as_ref() == Some(run) {
            self.read_the_log(cx);
        }
    }

    fn read_the_log(&mut self, cx: &mut Context<SchedulesPage>) {
        let Some(opened) = &self.opened else {
            return;
        };
        let has_a_log = |run: &&ScheduleRun| !matches!(run.outcome, RunOutcome::Skipped { .. });
        let Some(run) = opened.shown_run().filter(has_a_log) else {
            return;
        };
        let of = run_of(&opened.schedule, &run.id);
        let reading = self.connection.update(cx, |connection, cx| {
            connection.read_schedule_log(of.clone(), cx)
        });
        self.reading_log = cx.spawn(async move |page, cx| {
            let read = reading.await;
            page.update(cx, |page, cx| page.log_read(of, read, cx)).ok();
        });
    }

    fn log_read(
        &mut self,
        of: ScheduleRunParams,
        read: Result<ScheduleLog, CallError>,
        cx: &mut Context<SchedulesPage>,
    ) {
        let opened = self.opened.as_mut();
        let Some(opened) = opened.filter(|opened| opened.schedule == of.schedule) else {
            return;
        };
        opened.log = Some(Log {
            run: of.run,
            read: read.map_err(|error| error.to_string()),
        });
        opened.scroll.scroll_to_bottom();
        if let Some(NotificationButton::AskAnAgent) = opened.button.take() {
            self.ask_about_the_shown_run(cx);
        }
        cx.notify();
    }

    fn ask_about_the_shown_run(&self, cx: &mut Context<SchedulesPage>) {
        let Some(opened) = &self.opened else {
            return;
        };
        let failed = opened.shown_run().filter(|run| run.outcome.has_failed());
        if let Some((schedule, run)) = self.schedule(&opened.schedule).zip(failed) {
            let why = why_it_failed(run, opened.log_text(&run.id));
            cx.emit(about_a_run(schedule, run, why, &self.now()));
        }
    }
}
