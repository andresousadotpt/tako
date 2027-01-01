pub mod agent_add;
pub mod asked;
mod blank;
pub mod bot_tools;
pub mod check;
pub mod coach_tools;
mod concepts;
pub mod context;
pub mod deliver;
pub mod edit;
pub mod entry;
mod evidence;
pub mod found;
pub mod handler;
pub mod history;
mod item_add;
pub mod learner_get;
pub mod list;
pub mod loop_tools;
mod map;
mod notes;
pub mod output;
mod passed_tests;
mod pretest;
pub mod problems;
mod proof;
pub mod reconnect;
pub mod relay;
mod scribe_tools;
pub mod seen;
pub mod server;
pub mod sign_in;
pub mod sign_in_needed;
mod task_files;
pub mod token;
pub mod tools;
pub mod untrusted;
mod words;
pub mod yours;

use std::net::SocketAddr;
use std::sync::OnceLock;

use self::seen::SeenCapabilities;
use self::sign_in::SignIns;
use self::sign_in_needed::SignInNeeded;
use self::token::Tokens;

pub const SERVER_NAME: &str = "tako";

#[derive(Default)]
pub struct Mcp {
    tokens: Tokens,
    capabilities: SeenCapabilities,
    sign_in_needed: SignInNeeded,
    sign_ins: SignIns,
    address: OnceLock<SocketAddr>,
}

impl Mcp {
    pub fn tokens(&self) -> &Tokens {
        &self.tokens
    }

    pub fn capabilities(&self) -> &SeenCapabilities {
        &self.capabilities
    }

    pub fn sign_in_needed(&self) -> &SignInNeeded {
        &self.sign_in_needed
    }

    pub fn sign_ins(&self) -> &SignIns {
        &self.sign_ins
    }

    pub fn address(&self) -> Option<SocketAddr> {
        self.address.get().copied()
    }

    pub fn listening_at(&self, address: SocketAddr) {
        let _ = self.address.set(address);
    }
}
