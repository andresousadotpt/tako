mod agent;
mod client;
mod handoff;
mod profile;
mod script;
mod tako_tools;

pub use agent::{SESSION_ID, serve};
pub use client::{Turn, one_turn};
pub use profile::FakeAgentProfile;
pub use script::{Answer, Handoff, Method, Permission, Script, ScriptError, ScriptedError, Step};

use std::path::{Path, PathBuf};

pub fn script_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join("fake-agent")
        .join(name)
}
