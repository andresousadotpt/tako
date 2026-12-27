use std::path::PathBuf;

use gpui::{Context, Task};
use tako_protocol::CallError;
use tako_protocol::arm_file::{ArmFileList, ArmFileListParams, ArmSetOffParams};
use tako_protocol::definition::{DefinitionCreateParams, DefinitionCreated};
use tako_protocol::loop_change::{LoopChangeParams, LoopReadParams, LoopText};
use tako_protocol::loop_file::LoopList;
use tako_protocol::types::Empty;

use super::Connection;

impl Connection {
    pub fn list_definitions(
        &self,
        params: ArmFileListParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<(ArmFileList, LoopList), CallError>> {
        self.call(cx, move |takod| {
            let arms = takod.list_arm_files(&params)?;
            let loops = takod.list_loops(params.folders)?;
            Ok((arms, loops))
        })
    }

    pub fn list_loops(
        &self,
        folders: Vec<PathBuf>,
        cx: &mut Context<Connection>,
    ) -> Task<Result<LoopList, CallError>> {
        self.call(cx, move |takod| takod.list_loops(folders))
    }

    pub fn read_loop(
        &self,
        params: LoopReadParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<LoopText, CallError>> {
        self.call(cx, move |takod| takod.read_loop(&params))
    }

    pub fn change_loop(
        &self,
        params: LoopChangeParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<LoopText, CallError>> {
        self.call(cx, move |takod| takod.change_loop(&params))
    }

    pub fn set_arm_off(
        &self,
        params: ArmSetOffParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<Empty, CallError>> {
        self.call(cx, move |takod| takod.set_arm_off(&params))
    }

    pub fn create_definition(
        &self,
        params: DefinitionCreateParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<DefinitionCreated, CallError>> {
        self.call(cx, move |takod| takod.create_definition(&params))
    }
}
