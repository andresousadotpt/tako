use std::path::Path;
use std::sync::Arc;

use crate::client::{CallError, Client};
use crate::message::{Notification, Outcome, Request};
use crate::storage::{SettingsGetResult, SettingsSetParams};
use crate::trust::RepoTrust;
use crate::types::{ClientKind, Empty, HelloResult, SessionListResult, Status, StopAllResult};

#[derive(Debug, Clone, PartialEq)]
pub enum Incoming {
    Request(Request),
    Notification(Notification),
    Closed,
}

pub type Listener = Arc<dyn Fn(Incoming) + Send + Sync>;

pub trait Takod: Send + Sync {
    fn hello(&self, client: ClientKind) -> Result<HelloResult, CallError>;
    fn status(&self) -> Result<Status, CallError>;
    fn list_sessions(&self) -> Result<SessionListResult, CallError>;
    fn stop_all(&self) -> Result<StopAllResult, CallError>;
    fn quit_when_idle(&self) -> Result<Empty, CallError>;
    fn get_settings(&self) -> Result<SettingsGetResult, CallError>;
    fn set_setting(&self, params: &SettingsSetParams) -> Result<Empty, CallError>;
    fn get_repo_trust(&self, folder: &Path) -> Result<RepoTrust, CallError>;
    fn set_repo_trust(&self, folder: &Path, digest: &str) -> Result<Empty, CallError>;
    fn respond(&self, id: u64, outcome: Outcome) -> Result<(), CallError>;
    fn listen(&self, listener: Listener);
}

impl Takod for Client {
    fn hello(&self, client: ClientKind) -> Result<HelloResult, CallError> {
        Client::hello(self, client)
    }

    fn status(&self) -> Result<Status, CallError> {
        Client::status(self)
    }

    fn list_sessions(&self) -> Result<SessionListResult, CallError> {
        Client::list_sessions(self)
    }

    fn stop_all(&self) -> Result<StopAllResult, CallError> {
        Client::stop_all(self)
    }

    fn quit_when_idle(&self) -> Result<Empty, CallError> {
        Client::quit_when_idle(self)
    }

    fn get_settings(&self) -> Result<SettingsGetResult, CallError> {
        Client::get_settings(self)
    }

    fn set_setting(&self, params: &SettingsSetParams) -> Result<Empty, CallError> {
        Client::set_setting(self, params)
    }

    fn get_repo_trust(&self, folder: &Path) -> Result<RepoTrust, CallError> {
        Client::get_repo_trust(self, folder)
    }

    fn set_repo_trust(&self, folder: &Path, digest: &str) -> Result<Empty, CallError> {
        Client::set_repo_trust(self, folder, digest)
    }

    fn respond(&self, id: u64, outcome: Outcome) -> Result<(), CallError> {
        Client::respond(self, id, outcome)
    }

    fn listen(&self, listener: Listener) {
        Client::listen(self, listener)
    }
}
