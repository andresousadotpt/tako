use gpui::{Context, Task};
use tako_protocol::CallError;
use tako_protocol::index::IndexStatusResult;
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

    pub fn rebuild_index(&self, cx: &mut Context<Connection>) -> Task<Result<Empty, CallError>> {
        self.call(cx, |takod| takod.rebuild_index())
    }
}
