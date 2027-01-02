use std::collections::HashMap;

use tako_protocol::RpcError;
use tako_protocol::agent::PermissionMode;
use tako_protocol::bot::{BotId, BotRun, BotRunState};
use tako_protocol::notifier::About;
use tako_protocol::types::SessionId;

use super::Daemon;
use crate::bots::Stretch;
use crate::bots::record::{self, BotRecord, Setup};
use crate::sessions::file::SessionFile;
use crate::sessions::{NewBotRun, Sessions};

const MOST_AT_WORK: usize = 3;

pub enum GoesOn {
    WithAnAnswer,
    WithAMessage { setup: Setup, mode: PermissionMode },
}

impl Daemon {
    pub fn open_bot_run(&self, new: NewBotRun) -> Result<Stretch, RpcError> {
        let mut shared = self.shared();
        refuse_with_no_room(&shared.sessions, &new.record.bot)?;
        let about = About::Bot(new.record.bot.clone());
        let opened = shared.sessions.open_for_a_bot(new).map_err(|error| {
            RpcError::internal(format!("Can't write the session file: {error}"))
        })?;
        let stretch = self.bots.begins(&opened.session);
        self.notifications.clear(&about);
        shared.work.bots += 1;
        self.stay_awake_for(shared.work);
        shared.notify_status_changed(&self.terminals);
        Ok(stretch)
    }

    pub fn go_on_with_bot_run(&self, run: &SessionId, with: GoesOn) -> Result<Stretch, RpcError> {
        let mut shared = self.shared();
        let file = shared.sessions.get(run);
        let record = file.and_then(|file| file.bot.clone());
        let record = record.ok_or_else(|| RpcError::not_found("run", &run.0))?;
        let name = &record.bot.name;
        if matches!(with, GoesOn::WithAnAnswer) && record.state != BotRunState::Stuck {
            let message = format!("{name} doesn't wait for an answer.");
            return Err(RpcError::invalid_request(message));
        }
        refuse_with_no_room(&shared.sessions, &record.bot)?;
        shared.sessions.change(run, |file| {
            let Some(record) = &mut file.bot else {
                return;
            };
            record.goes_on();
            if let GoesOn::WithAMessage { setup, mode } = with {
                record.setup = setup;
                file.mode = mode;
            }
        });
        let stretch = self.bots.begins(run);
        self.notifications.clear(&About::Bot(record.bot));
        shared.work.bots += 1;
        self.stay_awake_for(shared.work);
        shared.notify_status_changed(&self.terminals);
        Ok(stretch)
    }

    pub fn room_for(&self, bot: &BotId) -> Result<(), RpcError> {
        refuse_with_no_room(&self.shared().sessions, bot)
    }

    pub fn bot_run_ended(&self) {
        self.work_ended(|work| work.bots = work.bots.saturating_sub(1));
        self.notify_status_changed();
    }

    pub fn change_bot_run(&self, run: &SessionId, change: impl FnOnce(&mut BotRecord)) {
        self.shared().sessions.change(run, |file| {
            if let Some(record) = &mut file.bot {
                change(record);
            }
        });
    }

    pub fn give_up_on_a_stuck_bot_run(&self, bot: &BotId) -> bool {
        let newest = self.newest_run_of_bot(bot);
        let Some(stuck) = newest.filter(|run| run.state == BotRunState::Stuck) else {
            return false;
        };
        self.change_bot_run(&stuck.run, |record| {
            record.state = BotRunState::Stopped;
            record.why = None;
        });
        self.notifications.clear(&About::Bot(bot.clone()));
        true
    }

    pub fn is_a_bots(&self, session: &SessionId) -> bool {
        let shared = self.shared();
        let file = shared.sessions.get(session);
        file.is_some_and(|file| !file.is_yours())
    }

    pub fn working_bot_run(&self, bot: &BotId) -> Option<SessionId> {
        let shared = self.shared();
        let mut runs = shared.sessions.of_bots();
        runs.find(|file| works(file, bot))
            .map(|file| file.session.clone())
    }

    pub fn working_bot_runs(&self) -> Vec<SessionId> {
        let shared = self.shared();
        let working = shared.sessions.of_bots().filter(|file| is_working(file));
        working.map(|file| file.session.clone()).collect()
    }

    pub fn runs_of_bot(&self, bot: &BotId) -> Vec<BotRun> {
        let ended: HashMap<_, _> = self.pull_requests().ended().into_iter().collect();
        let shared = self.shared();
        let own = shared.sessions.of_bots().filter(|file| is_of(file, bot));
        let own = own.filter_map(record::shown).map(|mut run| {
            if let Some(work) = &mut run.work {
                work.pull_request_ended = ended.get(&run.run).map(|ended| ended.how);
            }
            run
        });
        let mut runs: Vec<BotRun> = own.collect();
        runs.sort_by(|one, other| other.started.cmp(&one.started));
        runs
    }

    pub fn newest_run_of_bot(&self, bot: &BotId) -> Option<BotRun> {
        self.runs_of_bot(bot).into_iter().next()
    }
}

fn refuse_with_no_room(sessions: &Sessions, bot: &BotId) -> Result<(), RpcError> {
    let working: Vec<&SessionFile> = sessions.of_bots().filter(|file| is_working(file)).collect();
    let message = if working.iter().any(|file| is_of(file, bot)) {
        format!("{} works already.", bot.name)
    } else if working.len() >= MOST_AT_WORK {
        format!("{MOST_AT_WORK} bots work already. Try again when one of them ends.")
    } else {
        return Ok(());
    };
    Err(RpcError::invalid_request(message))
}

fn works(file: &SessionFile, bot: &BotId) -> bool {
    is_of(file, bot) && is_working(file)
}

fn is_of(file: &SessionFile, bot: &BotId) -> bool {
    file.bot.as_ref().is_some_and(|record| record.bot == *bot)
}

fn is_working(file: &SessionFile) -> bool {
    let record = file.bot.as_ref();
    record.is_some_and(|record| record.state == BotRunState::Working)
}
