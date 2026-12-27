use std::path::Path;

use crate::comment::Comment;
use crate::{astro, grammar, plain};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Rust,
    Shell,
    Toml,
    Yaml,
    Markdown,
    TypeScript,
    JavaScript,
    Astro,
    Css,
    Json,
    Xml,
    Sql,
    TreeSitterQuery,
    Makefile,
    GitIgnore,
    CodeOwners,
    NotCode,
}

impl Kind {
    pub fn of(path: &str) -> Option<Kind> {
        let path = Path::new(path);
        let name = path.file_name()?.to_str()?;
        Kind::by_name(name).or_else(|| Kind::by_extension(path.extension()?.to_str()?))
    }

    fn by_name(name: &str) -> Option<Kind> {
        match name {
            "Makefile" => Some(Kind::Makefile),
            ".gitignore" => Some(Kind::GitIgnore),
            "CODEOWNERS" => Some(Kind::CodeOwners),
            ".prettierrc" => Some(Kind::Json),
            "LICENSE" => Some(Kind::NotCode),
            _ => None,
        }
    }

    fn by_extension(extension: &str) -> Option<Kind> {
        match extension {
            "rs" => Some(Kind::Rust),
            "sh" => Some(Kind::Shell),
            "toml" => Some(Kind::Toml),
            "yaml" | "yml" => Some(Kind::Yaml),
            "md" => Some(Kind::Markdown),
            "ts" => Some(Kind::TypeScript),
            "js" | "mjs" => Some(Kind::JavaScript),
            "astro" => Some(Kind::Astro),
            "css" => Some(Kind::Css),
            "json" => Some(Kind::Json),
            "svg" | "plist" => Some(Kind::Xml),
            "sql" => Some(Kind::Sql),
            "scm" => Some(Kind::TreeSitterQuery),
            "png" | "ttf" | "bin" | "figcraft" | "golden" | "sha256" | "txt" => Some(Kind::NotCode),
            _ => None,
        }
    }

    pub fn comments(self, source: &str) -> Result<Vec<Comment>, String> {
        match self {
            Kind::Rust => grammar::rust(source),
            Kind::Shell => grammar::shell(source),
            Kind::Toml => grammar::toml(source),
            Kind::Yaml => grammar::yaml(source),
            Kind::Markdown => grammar::markdown(source),
            Kind::TypeScript => grammar::typescript(source),
            Kind::JavaScript => grammar::javascript(source),
            Kind::Astro => astro::comments(source),
            Kind::Css => Ok(plain::css(source)),
            Kind::Json => Ok(plain::json(source)),
            Kind::Xml => Ok(plain::xml(source)),
            Kind::Sql => Ok(plain::sql(source)),
            Kind::TreeSitterQuery => Ok(plain::tree_sitter_query(source)),
            Kind::Makefile => Ok(plain::makefile(source)),
            Kind::GitIgnore => Ok(plain::git_ignore(source)),
            Kind::CodeOwners => Ok(plain::code_owners(source)),
            Kind::NotCode => Ok(Vec::new()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_wins_over_the_extension() {
        assert_eq!(Kind::of("a/b/Makefile"), Some(Kind::Makefile));
        assert_eq!(Kind::of("spikes/a/.gitignore"), Some(Kind::GitIgnore));
        assert_eq!(Kind::of("a/b.rs"), Some(Kind::Rust));
    }

    #[test]
    fn a_new_kind_of_file_has_no_answer() {
        assert_eq!(Kind::of("tool.py"), None);
        assert_eq!(Kind::of("Dockerfile"), None);
    }
}
