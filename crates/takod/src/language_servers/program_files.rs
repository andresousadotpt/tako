pub mod accepted;
mod cargo_config;
mod folders;
mod scan;

pub use scan::{Content, Found, folders_above, scan};

const RUST_ANALYZER_TOML: &str = "rust-analyzer.toml";
pub const CARGO_FOLDER: &str = ".cargo";
const CARGO_CONFIGS: [&str; 2] = [".cargo/config.toml", ".cargo/config"];
const PROGRAM_FILES: [&str; 5] = [
    CARGO_CONFIGS[0],
    CARGO_CONFIGS[1],
    "rust-toolchain.toml",
    "rust-toolchain",
    RUST_ANALYZER_TOML,
];
