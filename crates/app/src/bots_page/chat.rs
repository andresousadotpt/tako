mod allow;
mod draw;
mod endings;
mod message;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use gpui::{App, AppContext, Context, Entity, Subscription, Task, Window};
use gpui_component::input::{InputEvent, TextareaState};
use gpui_component::message_scroller::MessageScrollerState;
use tako_app::live_sessions::{History, LiveSession};
use tako_protocol::bot::{Bot, BotId, BotRun, BotRunState, StartedBy};
use tako_protocol::types::SessionId;

use super::BotsPage;
use crate::composer;
use crate::entry_rows::Toggle;
use crate::labels::history_failed;

pub(super) struct Chat {
    composer: Entity<TextareaState>,
    placeholder: String,
    typing_to: Option<BotId>,
    unsent: HashMap<BotId, String>,
    scroller: Entity<MessageScrollerState>,
    pub older: Option<BotRun>,
    shown: Option<Shown>,
    asked_for: Option<(SessionId, u64)>,
    cant_load: Option<String>,
    open_entries: HashSet<usize>,
    allowed: BTreeSet<String>,
    is_sending: bool,
    loading: Option<Task<()>>,
    _enter: Subscription,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Shown {
    bot: BotId,
    run: Option<SessionId>,
    rows: Vec<Row>,
    revision: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Row {
    Goal,
    Started,
    FirstMessage,
    Entry(usize),
    CantLoad,
    End,
}

impl Chat {
    pub fn new(window: &mut Window, cx: &mut Context<BotsPage>) -> Chat {
        let input = cx.new(|cx| composer::text_state(window, cx));
        let enter = cx.subscribe_in(&input, window, |page, _, event, window, cx| {
            if let InputEvent::PressEnter { shift: false, .. } = event {
                page.send_what_you_typed(window, cx);
            }
        });
        Chat {
            composer: input,
            placeholder: String::new(),
            typing_to: None,
            unsent: HashMap::new(),
            scroller: cx.new(|cx| MessageScrollerState::new(0, cx)),
            older: None,
            shown: None,
            asked_for: None,
            cant_load: None,
            open_entries: HashSet::new(),
            allowed: BTreeSet::new(),
            is_sending: false,
            loading: None,
            _enter: enter,
        }
    }

    pub fn forget_what_you_did(&mut self) {
        self.open_entries.clear();
        self.allowed.clear();
    }

    #[cfg(test)]
    pub fn allow(&mut self, what: String) {
        self.allowed.insert(what);
    }

    fn rows_of(&self, run: Option<&BotRun>, entries: usize) -> Vec<Row> {
        let Some(run) = run else {
            return vec![Row::Goal];
        };
        let goal = self.older.is_none().then_some(Row::Goal);
        let mut rows = Vec::from_iter(goal);
        rows.push(Row::Started);
        if let StartedBy::Message { .. } = run.started_by {
            rows.push(Row::FirstMessage);
        }
        rows.extend((0..entries).map(Row::Entry));
        if self.cant_load.is_some() {
            rows.push(Row::CantLoad);
        }
        if run.state != BotRunState::Working {
            rows.push(Row::End);
        }
        rows
    }
}

impl BotsPage {
    pub(super) fn shown_run(&self) -> Option<&BotRun> {
        let older = self.chat.older.as_ref();
        older.or(self.selected_bot()?.newest.as_ref())
    }

    fn live_run<'a>(&self, cx: &'a App) -> Option<&'a LiveSession> {
        let run = &self.shown_run()?.run;
        let connection = self.connection.read(cx);
        connection.live_sessions().session(run)
    }

    pub(super) fn follow_the_run(&mut self, cx: &mut Context<BotsPage>) {
        if !self.is_open {
            return;
        }
        if self.is_connected(cx) {
            self.load_the_run(cx);
        }
        self.sync_the_rows(cx);
    }

    fn load_the_run(&mut self, cx: &mut Context<BotsPage>) {
        let Some(run) = self.shown_run().map(|run| run.run.clone()) else {
            return;
        };
        let asked_for = (run.clone(), self.connection.read(cx).generation());
        if self.chat.asked_for.as_ref() != Some(&asked_for) {
            self.chat.asked_for = Some(asked_for);
            self.chat.cant_load = None;
            let loading = self
                .connection
                .update(cx, |connection, cx| connection.load_session(run, cx));
            self.load_with(loading, cx);
            return;
        }
        if self.chat.loading.is_some() || self.chat.cant_load.is_some() {
            return;
        }
        let live = self.live_run(cx);
        let arm = live.and_then(|live| {
            let own = &live.info().arms.first()?.arm;
            let is_new = live.arm(own)?.history() == History::NotLoaded;
            is_new.then(|| own.clone())
        });
        if let Some(arm) = arm {
            let loading = self
                .connection
                .update(cx, |connection, cx| connection.load_history(arm, cx));
            self.load_with(loading, cx);
        }
    }

    fn load_with(
        &mut self,
        loading: Task<Result<(), tako_protocol::CallError>>,
        cx: &mut Context<BotsPage>,
    ) {
        self.chat.loading = Some(cx.spawn(async move |page, cx| {
            let loaded = loading.await;
            page.update(cx, |page, cx| {
                page.chat.loading = None;
                if let Err(error) = loaded
                    && !matches!(error, tako_protocol::CallError::Closed)
                {
                    page.chat.cant_load = Some(history_failed(&error.to_string()));
                }
                page.follow_the_run(cx);
                cx.notify();
            })
            .ok();
        }));
    }

    fn sync_the_rows(&mut self, cx: &mut Context<BotsPage>) {
        let Some(bot) = self.selected_bot().map(|bot| bot.id.clone()) else {
            self.chat.shown = None;
            return;
        };
        let live = self.live_run(cx);
        let transcript = live.and_then(|live| {
            let own = &live.info().arms.first()?.arm;
            Some(live.arm(own)?.transcript())
        });
        let seen = self.chat.shown.as_ref().map_or(0, |shown| shown.revision);
        let changed: HashSet<usize> = transcript
            .map(|transcript| transcript.changed_since(seen).collect())
            .unwrap_or_default();
        let run = self.shown_run();
        let now = Shown {
            bot,
            run: run.map(|run| run.run.clone()),
            rows: self.chat.rows_of(
                run,
                transcript.map_or(0, |transcript| transcript.entries().len()),
            ),
            revision: transcript.map_or(0, |transcript| transcript.revision()),
        };
        let before = self.chat.shown.replace(now.clone());
        let goes_on = before.filter(|before| {
            (&before.bot, &before.run) == (&now.bot, &now.run) && before.revision <= now.revision
        });
        let Some(before) = goes_on else {
            self.chat.forget_what_you_did();
            return self.chat.scroller.update(cx, |scroller, cx| {
                scroller.reset(now.rows.len(), cx);
            });
        };
        let same = before.rows.iter().zip(&now.rows);
        let same = same.take_while(|(before, now)| before == now).count();
        let moves = now.rows[..same]
            .iter()
            .enumerate()
            .filter(|(_, row)| !matches!(row, Row::Entry(index) if !changed.contains(index)));
        let moves: Vec<usize> = moves.map(|(place, _)| place).collect();
        self.chat.scroller.update(cx, |scroller, cx| {
            for place in moves {
                scroller.remeasure_items(place..place + 1, cx);
            }
            if same < before.rows.len() || same < now.rows.len() {
                scroller.splice(same..before.rows.len(), now.rows.len() - same, cx);
            }
        });
    }

    fn toggle_entry(&mut self, index: usize, cx: &mut Context<BotsPage>) {
        if !self.chat.open_entries.remove(&index) {
            self.chat.open_entries.insert(index);
        }
        let rows = self.chat.shown.iter().flat_map(|shown| &shown.rows);
        let place = rows.into_iter().position(|row| *row == Row::Entry(index));
        if let Some(place) = place {
            self.chat.scroller.update(cx, |scroller, cx| {
                scroller.remeasure_items(place..place + 1, cx);
            });
        }
        cx.notify();
    }

    fn toggles_an_entry(&self, cx: &Context<BotsPage>) -> Toggle {
        let page = cx.entity().downgrade();
        Rc::new(move |index, cx| {
            page.update(cx, |page, cx| page.toggle_entry(index, cx))
                .ok();
        })
    }
}

fn is_the_same_run(bot: &Bot, run: &SessionId) -> bool {
    bot.newest.as_ref().is_some_and(|newest| newest.run == *run)
}
