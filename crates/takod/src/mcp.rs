pub mod agent_add;
pub mod check;
pub mod context;
pub mod deliver;
pub mod edit;
pub mod entry;
pub mod found;
pub mod handler;
pub mod list;
pub mod output;
pub mod problems;
pub mod seen;
pub mod server;
pub mod token;
pub mod tools;
pub mod yours;

use std::net::SocketAddr;
use std::sync::OnceLock;

use self::seen::SeenCapabilities;
use self::token::Tokens;

pub const SERVER_NAME: &str = "tako";

#[derive(Default)]
pub struct Mcp {
    tokens: Tokens,
    capabilities: SeenCapabilities,
    address: OnceLock<SocketAddr>,
}

impl Mcp {
    pub fn tokens(&self) -> &Tokens {
        &self.tokens
    }

    pub fn capabilities(&self) -> &SeenCapabilities {
        &self.capabilities
    }

    pub fn address(&self) -> Option<SocketAddr> {
        self.address.get().copied()
    }

    pub fn listening_at(&self, address: SocketAddr) {
        let _ = self.address.set(address);
    }
}
