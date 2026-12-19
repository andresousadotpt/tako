pub mod agent;
pub mod arm;
pub mod attach;
pub mod client;
pub mod code;
pub mod error;
pub mod frame;
pub mod home;
pub mod index;
pub mod message;
pub mod method;
pub mod mode;
pub mod permission;
pub mod rule;
pub mod session;
pub mod start;
pub mod storage;
pub mod takod;
pub mod trust;
pub mod types;

pub use client::{CallError, Client};
pub use error::RpcError;
pub use message::{Message, Notification, Outcome, Request, Response};
pub use start::{LaunchError, Launcher, StartError, connect_or_start};
pub use takod::{Incoming, Listener, Takod};

pub const PROTOCOL: u32 = 11;
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
