use std::env;
use std::path::PathBuf;

use gpui::{AsyncApp, Context, Task, WeakEntity};
use tako_protocol::scratch::ScratchSaveAsParams;
use tako_protocol::session::{ArmState, SessionInfo};
use tako_protocol::types::SessionId;

use super::Connection;
use crate::labels::save_as_folder::{cant_save, new_folder_name};
use crate::link_state::LinkState;
use crate::sessions::title_of;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderSave {
    Asks,
    Runs,
    Failed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Saved {
    Yes,
    No,
}

impl Connection {
    pub fn folder_save(&self, session: &SessionId) -> Option<&FolderSave> {
        self.folder_saves.get(session)
    }

    pub fn failed_folder_save(&self, session: &SessionId) -> Option<&str> {
        match self.folder_save(session)? {
            FolderSave::Failed(why) => Some(why),
            FolderSave::Asks | FolderSave::Runs => None,
        }
    }

    pub fn saves_a_folder(&self, session: &SessionId) -> bool {
        matches!(
            self.folder_save(session),
            Some(FolderSave::Asks | FolderSave::Runs)
        )
    }

    pub fn can_save_as_a_folder(&self, session: &SessionId) -> bool {
        let Some(live) = self.live.session(session) else {
            return false;
        };
        let info = live.info();
        let is_free = !self.saves_a_folder(session) && !has_a_busy_arm(info);
        self.state == LinkState::Connected && is_free && !self.runs_a_shell_there(info)
    }

    fn runs_a_shell_there(&self, info: &SessionInfo) -> bool {
        let Some(scratch) = &info.scratch else {
            return false;
        };
        let mut listed = self.terminals.of(&info.session).iter();
        listed.any(|listed| listed.runs() && listed.terminal.folder.starts_with(scratch))
    }

    #[cfg(test)]
    pub fn fail_the_folder_save(&mut self, session: SessionId, why: &str) {
        let failed = FolderSave::Failed(why.to_string());
        self.folder_saves.insert(session, failed);
    }

    pub fn forget_the_failed_folder_save(
        &mut self,
        session: &SessionId,
        cx: &mut Context<Connection>,
    ) {
        if self.failed_folder_save(session).is_some() {
            self.folder_saves.remove(session);
            cx.notify();
        }
    }

    pub fn save_as_a_folder(
        &mut self,
        session: SessionId,
        cx: &mut Context<Connection>,
    ) -> Task<Saved> {
        if !self.can_save_as_a_folder(&session) {
            return Task::ready(Saved::No);
        }
        let name = new_folder_name(&title_of(&session, &self.sessions));
        let first_shown = env::home_dir().unwrap_or_else(|| PathBuf::from("/"));
        let picking = cx.prompt_for_new_path(&first_shown, Some(&name));
        self.folder_saves.insert(session.clone(), FolderSave::Asks);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let picked = match picking.await {
                Ok(Ok(picked)) => picked,
                Ok(Err(error)) => {
                    let failed = Some(FolderSave::Failed(error.to_string()));
                    set(&this, &session, failed, cx);
                    return Saved::No;
                }
                Err(_) => None,
            };
            match picked {
                Some(to) => save(&this, session, to, cx).await,
                None => {
                    set(&this, &session, None, cx);
                    Saved::No
                }
            }
        })
    }
}

async fn save(
    this: &WeakEntity<Connection>,
    session: SessionId,
    to: PathBuf,
    cx: &mut AsyncApp,
) -> Saved {
    let params = ScratchSaveAsParams {
        session: session.clone(),
        to,
    };
    set(this, &session, Some(FolderSave::Runs), cx);
    let saving = this.update(cx, |connection, cx| {
        connection.call(cx, move |takod| takod.save_as_a_folder(&params))
    });
    let Ok(saving) = saving else {
        return Saved::No;
    };
    let failed = saving.await.err();
    let failed = failed.map(|error| cant_save(&error, env::home_dir().as_deref()));
    let saved = if failed.is_none() {
        Saved::Yes
    } else {
        Saved::No
    };
    set(this, &session, failed.map(FolderSave::Failed), cx);
    saved
}

fn set(
    this: &WeakEntity<Connection>,
    session: &SessionId,
    save: Option<FolderSave>,
    cx: &mut AsyncApp,
) {
    this.update(cx, |connection, cx| {
        match save {
            Some(save) => connection.folder_saves.insert(session.clone(), save),
            None => connection.folder_saves.remove(session),
        };
        cx.notify();
    })
    .ok();
}

fn has_a_busy_arm(info: &SessionInfo) -> bool {
    let mut arms = info.arms.iter();
    arms.any(|arm| arm.in_turn || arm.prompt_waits || arm.state == ArmState::Attached)
}
