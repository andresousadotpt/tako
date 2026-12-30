use std::collections::BTreeMap;

use serde_json::Value;
use tako_protocol::arm::ArmId;

use crate::practice::is_about_a_call;

#[derive(Debug, Default)]
pub struct CallOrder {
    heard: u64,
    starts: BTreeMap<ArmId, BTreeMap<String, u64>>,
}

impl CallOrder {
    pub fn hear(&mut self, arm: &ArmId, update: &Value) {
        let Some(call) = update["toolCallId"].as_str() else {
            return;
        };
        if !is_about_a_call(update) {
            return;
        }
        let calls = self.starts.entry(arm.clone()).or_default();
        if !calls.contains_key(call) {
            self.heard += 1;
            calls.insert(call.to_string(), self.heard);
        }
    }

    pub fn start_of(&self, arm: &ArmId, call: &str) -> Option<u64> {
        self.starts.get(arm)?.get(call).copied()
    }

    pub fn forget(&mut self, arm: &ArmId) {
        self.starts.remove(arm);
    }
}
