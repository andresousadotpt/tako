use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use tako_protocol::arm::ArmId;

pub const TOKEN_BYTES: usize = 32;

#[derive(Debug, Clone, PartialEq)]
pub struct Grant {
    pub arm: ArmId,
    pub agent: String,
    pub context: String,
    pub search_tools_meta: Map<String, Value>,
}

type TokenHash = [u8; 32];

struct Held {
    hash: TokenHash,
    grant: Arc<Grant>,
}

#[derive(Default)]
pub struct Tokens {
    held: Mutex<Vec<Held>>,
}

impl Tokens {
    pub fn issue(&self, grant: Grant) -> Result<String, getrandom::Error> {
        let mut bytes = [0u8; TOKEN_BYTES];
        getrandom::fill(&mut bytes)?;
        let token = URL_SAFE_NO_PAD.encode(bytes);
        let held = Held {
            hash: hash_of(&token),
            grant: Arc::new(grant),
        };
        self.held().push(held);
        Ok(token)
    }

    pub fn find(&self, token: &str) -> Option<Arc<Grant>> {
        let presented = hash_of(token);
        self.held()
            .iter()
            .find(|held| bool::from(held.hash.ct_eq(&presented)))
            .map(|held| Arc::clone(&held.grant))
    }

    pub fn end_arm(&self, arm: &ArmId) {
        self.held().retain(|held| held.grant.arm != *arm);
    }

    fn held(&self) -> MutexGuard<'_, Vec<Held>> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn hash_of(token: &str) -> TokenHash {
    Sha256::digest(token.as_bytes()).into()
}

#[cfg(test)]
pub fn grant_for(arm: &str) -> Grant {
    Grant {
        arm: ArmId(arm.to_string()),
        agent: "fake".to_string(),
        context: "tako holds your notes.".to_string(),
        search_tools_meta: Map::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_finds_its_grant() {
        let tokens = Tokens::default();
        let token = tokens.issue(grant_for("fake-1")).unwrap();
        assert_eq!(tokens.find(&token).unwrap().arm.0, "fake-1");
    }

    #[test]
    fn a_token_is_32_random_bytes_in_base64url() {
        let tokens = Tokens::default();
        let first = tokens.issue(grant_for("fake-1")).unwrap();
        let second = tokens.issue(grant_for("fake-1")).unwrap();
        assert_eq!(URL_SAFE_NO_PAD.decode(&first).unwrap().len(), TOKEN_BYTES);
        assert_ne!(first, second);
    }

    #[test]
    fn a_wrong_token_finds_nothing() {
        let tokens = Tokens::default();
        tokens.issue(grant_for("fake-1")).unwrap();
        assert!(tokens.find("not-a-token").is_none());
    }

    #[test]
    fn ending_an_arm_ends_only_its_tokens() {
        let tokens = Tokens::default();
        let ended = tokens.issue(grant_for("fake-1")).unwrap();
        let kept = tokens.issue(grant_for("fake-2")).unwrap();
        tokens.end_arm(&ArmId("fake-1".to_string()));
        assert!(tokens.find(&ended).is_none());
        assert!(tokens.find(&kept).is_some());
    }
}
