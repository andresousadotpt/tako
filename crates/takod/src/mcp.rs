pub mod check;
pub mod context;
pub mod entry;
pub mod handler;
pub mod output;
pub mod server;
pub mod token;
pub mod tools;

use std::net::SocketAddr;
use std::sync::OnceLock;

use self::token::Tokens;

pub const SERVER_NAME: &str = "tako";

#[derive(Default)]
pub struct Mcp {
    tokens: Tokens,
    address: OnceLock<SocketAddr>,
}

impl Mcp {
    pub fn tokens(&self) -> &Tokens {
        &self.tokens
    }

    pub fn address(&self) -> Option<SocketAddr> {
        self.address.get().copied()
    }

    pub fn listening_at(&self, address: SocketAddr) {
        let _ = self.address.set(address);
    }
}
