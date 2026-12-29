use std::path::PathBuf;

use gpui::{Context, Task};
use tako_protocol::CallError;
use tako_protocol::business_knowledge::KeptRules;
use tako_protocol::loop_file::LoopList;
use tako_protocol::repo_settings::{RepoSettingsList, RepoSettingsSetParams};
use tako_protocol::storage::RepoId;
use tako_protocol::types::Empty;

use super::Connection;

pub struct RepoDetails {
    pub loops: Result<LoopList, CallError>,
    pub rules: Result<KeptRules, CallError>,
}

impl Connection {
    pub fn list_repo_settings(
        &self,
        cx: &mut Context<Connection>,
    ) -> Task<Result<RepoSettingsList, CallError>> {
        self.call(cx, |takod| takod.list_repo_settings())
    }

    pub fn set_repo_setting(
        &self,
        params: RepoSettingsSetParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<Empty, CallError>> {
        self.call(cx, move |takod| takod.set_repo_setting(&params))
    }

    pub fn repo_details(
        &self,
        repo: RepoId,
        folder: PathBuf,
        cx: &mut Context<Connection>,
    ) -> Task<Result<RepoDetails, CallError>> {
        self.call(cx, move |takod| {
            Ok(RepoDetails {
                loops: takod.list_loops(vec![folder]),
                rules: takod.kept_rules(&repo),
            })
        })
    }
}
