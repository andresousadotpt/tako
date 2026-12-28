use serde::{Deserialize, Serialize};

use crate::arm::ArmId;
use crate::client::{CallError, Client};
use crate::method;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextUse {
    pub used: u64,
    pub size: u64,
}

impl ContextUse {
    pub fn share(self) -> f32 {
        if self.size == 0 {
            return 0.0;
        }
        (self.used as f32 / self.size as f32).min(1.0)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArmUsage {
    pub context: Option<ContextUse>,
    pub tokens: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArmUsageChanged {
    pub arm: ArmId,
    pub usage: ArmUsage,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageLogSumParams {
    pub since: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageLogSumResult {
    pub agents: Vec<TokensUsed>,
    pub bots: Vec<TokensUsed>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokensUsed {
    pub name: String,
    pub tokens: Option<u64>,
}

impl Client {
    pub fn sum_usage_log(&self, since: &str) -> Result<UsageLogSumResult, CallError> {
        let params = UsageLogSumParams {
            since: since.to_string(),
        };
        self.call_with(method::USAGE_LOG_SUM, &params)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_share_never_leaves_the_ring() {
        let share = |used, size| ContextUse { used, size }.share();
        assert_eq!(share(50, 200), 0.25);
        assert_eq!(share(300, 200), 1.0);
        assert_eq!(share(300, 0), 0.0);
    }
}
