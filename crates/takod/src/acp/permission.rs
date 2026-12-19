use agent_client_protocol::v1::schema::{
    PermissionOptionId, PermissionOptionKind, RequestPermissionRequest,
};
use tako_protocol::arm::ArmId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArmContext {
    pub arm: ArmId,
    pub refuse_all: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    Answer(PermissionOptionId),
    Ask,
}

pub trait PermissionGate: Send + Sync {
    fn decide(&self, arm: &ArmContext, request: &RequestPermissionRequest) -> Decision;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ModeGate;

impl PermissionGate for ModeGate {
    fn decide(&self, arm: &ArmContext, request: &RequestPermissionRequest) -> Decision {
        if !arm.refuse_all {
            return Decision::Ask;
        }
        reject_option(request).map_or(Decision::Ask, Decision::Answer)
    }
}

fn reject_option(request: &RequestPermissionRequest) -> Option<PermissionOptionId> {
    [
        PermissionOptionKind::RejectOnce,
        PermissionOptionKind::RejectAlways,
    ]
    .iter()
    .find_map(|kind| {
        request
            .options
            .iter()
            .find(|option| option.kind == *kind)
            .map(|option| option.option_id.clone())
    })
}

#[cfg(test)]
mod tests {
    use agent_client_protocol::v1::schema::{
        PermissionOption, ToolCallUpdate, ToolCallUpdateFields,
    };

    use super::*;

    fn request(kinds: &[(&'static str, PermissionOptionKind)]) -> RequestPermissionRequest {
        let options = kinds
            .iter()
            .map(|(id, kind)| PermissionOption::new(*id, *id, *kind))
            .collect();
        let tool_call = ToolCallUpdate::new("run-1", ToolCallUpdateFields::new());
        RequestPermissionRequest::new("s", tool_call, options)
    }

    fn arm(refuse_all: bool) -> ArmContext {
        ArmContext {
            arm: ArmId("codex-1".to_string()),
            refuse_all,
        }
    }

    #[test]
    fn asks_you_by_default() {
        let request = request(&[("allow_once", PermissionOptionKind::AllowOnce)]);
        assert_eq!(ModeGate.decide(&arm(false), &request), Decision::Ask);
    }

    #[test]
    fn refuse_all_rejects_once() {
        let request = request(&[
            ("allow_once", PermissionOptionKind::AllowOnce),
            ("reject_always", PermissionOptionKind::RejectAlways),
            ("reject_once", PermissionOptionKind::RejectOnce),
        ]);
        assert_eq!(
            ModeGate.decide(&arm(true), &request),
            Decision::Answer(PermissionOptionId::new("reject_once"))
        );
    }

    #[test]
    fn refuse_all_asks_when_there_is_no_reject_option() {
        let request = request(&[("allow_once", PermissionOptionKind::AllowOnce)]);
        assert_eq!(ModeGate.decide(&arm(true), &request), Decision::Ask);
    }
}
