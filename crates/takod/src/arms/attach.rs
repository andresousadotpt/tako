use tako_protocol::RpcError;
use tako_protocol::arm::ArmId;
use tako_protocol::attach::ArmBusyData;

use super::{Arms, Registry};
use crate::clients::ConnectionId;

impl Arms {
    pub fn lock_for_attach(&self, arm: &ArmId, connection: ConnectionId) -> Result<(), RpcError> {
        let mut registry = self.registry();
        registry.refuse_attached(arm)?;
        registry.attached.insert(arm.clone(), connection);
        Ok(())
    }

    pub fn unlock(&self, arm: &ArmId, connection: ConnectionId) -> Result<(), RpcError> {
        let mut registry = self.registry();
        match registry.attached.get(arm) {
            Some(owner) if *owner != connection => Err(arm_busy(arm, true)),
            _ => {
                registry.attached.remove(arm);
                Ok(())
            }
        }
    }

    pub fn unlock_every_arm_of(&self, connection: ConnectionId) -> Vec<ArmId> {
        let mut registry = self.registry();
        let owned: Vec<ArmId> = registry
            .attached
            .iter()
            .filter(|(_, owner)| **owner == connection)
            .map(|(arm, _)| arm.clone())
            .collect();
        for arm in &owned {
            registry.attached.remove(arm);
        }
        owned
    }

    pub fn is_attached(&self, arm: &ArmId) -> bool {
        self.registry().attached.contains_key(arm)
    }
}

impl Arms {
    pub fn refuse_attached(&self, arm: &ArmId) -> Result<(), RpcError> {
        self.registry().refuse_attached(arm)
    }
}

impl Registry {
    pub(super) fn refuse_attached(&self, arm: &ArmId) -> Result<(), RpcError> {
        if self.attached.contains_key(arm) {
            Err(arm_busy(arm, true))
        } else {
            Ok(())
        }
    }
}

pub fn arm_busy(arm: &ArmId, attached: bool) -> RpcError {
    RpcError::arm_busy(ArmBusyData {
        arm: arm.clone(),
        attached,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::Value;
    use tako_protocol::code;
    use tako_protocol::storage::RepoId;
    use tako_protocol::types::SessionId;

    use super::*;
    use crate::arms::queued::QueuedPrompt;

    fn arm() -> ArmId {
        ArmId("fake-1".to_string())
    }

    #[test]
    fn a_second_attach_is_refused() {
        let arms = Arms::default();
        arms.lock_for_attach(&arm(), 1).unwrap();
        let error = arms.lock_for_attach(&arm(), 2).unwrap_err();
        assert_eq!(error.code, code::ARM_BUSY);
    }

    #[test]
    fn only_the_connection_that_attached_unlocks() {
        let arms = Arms::default();
        arms.lock_for_attach(&arm(), 1).unwrap();
        assert!(arms.unlock(&arm(), 2).is_err());
        arms.unlock(&arm(), 1).unwrap();
        assert!(!arms.is_attached(&arm()));
    }

    #[test]
    fn a_closed_connection_unlocks_its_arms() {
        let arms = Arms::default();
        arms.lock_for_attach(&arm(), 1).unwrap();
        assert_eq!(arms.unlock_every_arm_of(1), [arm()]);
        assert!(!arms.is_attached(&arm()));
    }

    #[test]
    fn a_prompt_to_an_attached_arm_is_refused() {
        let arms = Arms::default();
        let (arm, _commands) = arms.add(
            &SessionId("api".to_string()),
            &RepoId("github.com/acme/api".to_string()),
            "fake",
        );
        arms.lock_for_attach(&arm, 1).unwrap();
        let prompt = QueuedPrompt::Yours("Hi".to_string());
        let error = arms.submit(&arm, prompt, Value::Null).unwrap_err();
        assert_eq!(error.code, code::ARM_BUSY);
    }
}
