use tako_protocol::RpcError;
use tako_protocol::bot::{BotId, BotRun, BotRunState};
use tako_protocol::types::SessionId;

use super::Daemon;
use crate::bots::record::{self, BotRecord};
use crate::sessions::NewBotRun;
use crate::sessions::file::SessionFile;

impl Daemon {
    pub fn open_bot_run(&self, new: NewBotRun) -> Result<SessionId, RpcError> {
        let id = new.record.bot.clone();
        let mut shared = self.shared();
        let working = shared.sessions.of_bots().find(|file| works(file, &id));
        if working.is_some() {
            let message = format!("{} works already.", id.name);
            return Err(RpcError::invalid_request(message));
        }
        let opened = shared.sessions.open_for_a_bot(new).map_err(|error| {
            RpcError::internal(format!("Can't write the session file: {error}"))
        })?;
        self.bots.begins(&opened.session);
        shared.work.bots += 1;
        shared.notify_status_changed(&self.terminals);
        Ok(opened.session)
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
        let shared = self.shared();
        let own = shared.sessions.of_bots().filter(|file| is_of(file, bot));
        let mut runs: Vec<BotRun> = own.filter_map(record::shown).collect();
        runs.sort_by(|one, other| other.started.cmp(&one.started));
        runs
    }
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
