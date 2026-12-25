pub mod accepted;
mod cargo_config;
mod folders;
mod named;
mod paths;
mod registries;
mod repo_code;
mod scan;

use std::path::{Path, PathBuf};

use tako_protocol::language_server::RUST_ANALYZER_TOML;

pub use folders::{has_a_git_folder, is_named_like_a_program_file};
pub use paths::real_place;
pub use registries::LibrarySource;
pub use scan::{Content, Found, Problem, folders_above, scan, scan_only};

pub const CARGO_FOLDER: &str = ".cargo";
const PROGRAM_FILES: [(&str, Kind); 7] = [
    (".cargo/config.toml", Kind::CargoConfig),
    (".cargo/config", Kind::CargoConfig),
    ("rust-toolchain.toml", Kind::Toolchain),
    ("rust-toolchain", Kind::Toolchain),
    ("rust-project.json", Kind::RustProject),
    (".rust-project.json", Kind::RustProject),
    (RUST_ANALYZER_TOML, Kind::RustAnalyzer),
];

pub fn files_read_from_above(folder: &Path) -> impl Iterator<Item = PathBuf> {
    let read_from_above = PROGRAM_FILES
        .iter()
        .filter(|(_, kind)| kind.is_read_from_above());
    read_from_above.map(|(file, _)| folder.join(file))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    CargoConfig,
    Toolchain,
    RustProject,
    RustAnalyzer,
}

impl Kind {
    fn is_read_from_above(self) -> bool {
        matches!(self, Kind::CargoConfig | Kind::Toolchain)
    }
}
