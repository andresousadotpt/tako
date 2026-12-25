use gpui::SharedString;
use tako_protocol::language_server::{Language, SymbolKind};

use crate::editor::language_server::program_name;
use crate::labels::repo_or_folder::RepoOrFolder;

pub const FILTER: &str = "Filter symbols";
pub const NO_SYMBOLS: &str = "No symbols in this file";
pub const ONLY_PASSES_ON_NAMES: &str = "It only passes on names from other files.";
pub const REPO_SEARCH_LOOKS_FURTHER: &str = "⌘T looks in the whole repo.";
pub const KEYS: &str = "⇧⌘O";

pub fn word_for(kind: SymbolKind) -> &'static str {
    match kind {
        SymbolKind::Class => "class",
        SymbolKind::Constant => "constant",
        SymbolKind::Constructor => "constructor",
        SymbolKind::Enum => "enum",
        SymbolKind::EnumMember => "enum member",
        SymbolKind::Field => "field",
        SymbolKind::Function => "function",
        SymbolKind::Impl => "impl",
        SymbolKind::Interface => "interface",
        SymbolKind::Method => "method",
        SymbolKind::Module => "module",
        SymbolKind::Namespace => "namespace",
        SymbolKind::Property => "property",
        SymbolKind::Struct => "struct",
        SymbolKind::Trait => "trait",
        SymbolKind::Type => "type",
        SymbolKind::Variable => "variable",
        SymbolKind::Variant => "variant",
    }
}

pub fn no_name_matches(filter: &str) -> SharedString {
    format!("No name matches “{filter}”").into()
}

pub fn the_tree_shows_later(language: Language, own: RepoOrFolder) -> SharedString {
    let name = program_name(language);
    let word = own.word();
    format!("The tree shows when {name} has read the {word}.").into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_footer_names_the_program() {
        assert_eq!(
            the_tree_shows_later(Language::Rust, RepoOrFolder::Repo),
            "The tree shows when rust-analyzer has read the repo."
        );
    }
}
