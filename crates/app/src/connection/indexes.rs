use std::path::PathBuf;

use gpui::{Context, Task};
use tako_protocol::CallError;
use tako_protocol::index::{CodeSearchParams, CodeSearchResult, IndexStatusResult};
use tako_protocol::meaning::ReadAgainParams;
use tako_protocol::storage::FileVaultCheckResult;
use tako_protocol::types::Empty;

use super::Connection;

impl Connection {
    pub fn check_filevault(
        &self,
        cx: &mut Context<Connection>,
    ) -> Task<Result<FileVaultCheckResult, CallError>> {
        self.call(cx, |takod| takod.check_filevault())
    }

    pub fn index_status(
        &self,
        cx: &mut Context<Connection>,
    ) -> Task<Result<IndexStatusResult, CallError>> {
        self.call(cx, |takod| takod.index_status())
    }

    pub fn search_the_library(
        &self,
        query: String,
        most: u32,
        by_meaning: bool,
        cx: &mut Context<Connection>,
    ) -> Task<Result<CodeSearchResult, CallError>> {
        let params = CodeSearchParams {
            query,
            limit: Some(most),
            by_meaning,
            ..CodeSearchParams::default()
        };
        self.call(cx, move |takod| takod.search_code(&params))
    }

    pub fn read_again(
        &self,
        root: PathBuf,
        cx: &mut Context<Connection>,
    ) -> Task<Result<Empty, CallError>> {
        self.call(cx, move |takod| takod.read_again(&ReadAgainParams { root }))
    }

    pub fn rebuild_index(&self, cx: &mut Context<Connection>) -> Task<Result<Empty, CallError>> {
        self.call(cx, |takod| takod.rebuild_index())
    }
}
