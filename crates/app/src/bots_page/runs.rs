mod draw;

use gpui::{Context, Task};
use tako_protocol::CallError;
use tako_protocol::bot::{BotId, BotRun, BotRunState};
use tako_protocol::types::SessionId;

use super::tabs::BotTab;
use super::{BotsPage, labels};

#[derive(Default)]
pub(super) struct Runs {
    of: Option<BotId>,
    pub newest_first: Vec<BotRun>,
    open: Option<SessionId>,
    shows_all: bool,
    cant_list: Option<String>,
    reading: Option<Task<()>>,
}

impl BotsPage {
    pub(super) fn read_the_runs(&mut self, cx: &mut Context<BotsPage>) {
        if self.tab != BotTab::Runs || !self.is_open {
            return;
        }
        let Some(bot) = self.selected.clone() else {
            return;
        };
        if self.runs.of.as_ref() != Some(&bot) {
            self.runs = Runs {
                of: Some(bot.clone()),
                ..Runs::default()
            };
        }
        let listing = self
            .connection
            .update(cx, |connection, cx| connection.list_bot_runs(bot, cx));
        self.runs.reading = Some(cx.spawn(async move |page, cx| {
            let listed = listing.await;
            page.update(cx, |page, cx| page.runs.listed(listed, cx))
                .ok();
        }));
    }

    fn toggle_run(&mut self, run: SessionId, cx: &mut Context<BotsPage>) {
        let is_open = self.runs.open.as_ref() == Some(&run);
        self.runs.open = (!is_open).then_some(run);
        cx.notify();
    }

    fn show_all_runs(&mut self, cx: &mut Context<BotsPage>) {
        self.runs.shows_all = true;
        cx.notify();
    }

    pub(super) fn open_the_chat_of(&mut self, run: &SessionId, cx: &mut Context<BotsPage>) {
        let newest = self.selected_bot().and_then(|bot| bot.newest.as_ref());
        let is_newest = newest.is_some_and(|newest| newest.run == *run);
        let mut runs = self.runs.newest_first.iter();
        let run = runs.find(|listed| listed.run == *run).cloned();
        self.chat.older = run.filter(|_| !is_newest);
        self.follow_the_run(cx);
        self.show_tab(BotTab::Chat, cx);
    }

    pub(super) fn back_to_now(&mut self, cx: &mut Context<BotsPage>) {
        self.chat.older = None;
        self.follow_the_run(cx);
        cx.notify();
    }
}

impl Runs {
    fn listed(
        &mut self,
        listed: Result<tako_protocol::bot::BotRuns, CallError>,
        cx: &mut Context<BotsPage>,
    ) {
        match listed {
            Ok(listed) => {
                let was_empty = self.newest_first.is_empty();
                self.newest_first = listed.runs;
                self.cant_list = None;
                if was_empty {
                    let newest = self.newest_first.first();
                    let over = newest.filter(|run| run.state != BotRunState::Working);
                    self.open = over.map(|run| run.run.clone());
                }
            }
            Err(CallError::Closed) => {}
            Err(error) => self.cant_list = Some(labels::cant_do("list its runs", &error)),
        }
        cx.notify();
    }
}
