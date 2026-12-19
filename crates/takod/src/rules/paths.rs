use std::path::{Component, Path, PathBuf};

const HOME_PREFIX: &str = "~/";
const ANY_FOLDER: &str = "**";

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct PathBases {
    pub home: Option<PathBuf>,
    pub roots: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expanded {
    pub glob: String,
    pub path: String,
}

impl PathBases {
    pub fn new(home: Option<&Path>, roots: &[PathBuf]) -> PathBases {
        let mut real_roots: Vec<PathBuf> = roots.iter().map(|root| resolve(root)).collect();
        real_roots.dedup();
        PathBases {
            home: home.map(resolve),
            roots: real_roots,
        }
    }

    pub fn expand(&self, pattern: &str) -> Vec<Expanded> {
        if let Some(rest) = pattern.strip_prefix(HOME_PREFIX) {
            return self.home.iter().map(|home| under(home, rest)).collect();
        }
        if pattern.starts_with('/') {
            return vec![Expanded {
                glob: pattern.to_string(),
                path: pattern.to_string(),
            }];
        }
        let rest = if pattern.contains('/') {
            pattern.to_string()
        } else {
            format!("{ANY_FOLDER}/{pattern}")
        };
        self.roots.iter().map(|root| under(root, &rest)).collect()
    }
}

fn under(base: &Path, rest: &str) -> Expanded {
    let base_text = base.to_string_lossy();
    let base_text = base_text.trim_end_matches('/');
    Expanded {
        glob: format!("{}/{rest}", globset::escape(base_text)),
        path: format!("{base_text}/{rest}"),
    }
}

pub fn resolve(path: &Path) -> PathBuf {
    let mut missing = Vec::new();
    let mut existing = path.to_path_buf();
    loop {
        if let Ok(real) = existing.canonicalize() {
            return missing
                .iter()
                .rev()
                .fold(real, |path, part| path.join(part));
        }
        match (existing.file_name(), existing.parent()) {
            (Some(name), Some(parent)) => {
                missing.push(name.to_os_string());
                existing = parent.to_path_buf();
            }
            _ => return normal(path),
        }
    }
}

fn normal(path: &Path) -> PathBuf {
    path.components()
        .filter(|component| !matches!(component, Component::CurDir))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::symlink;

    use super::*;

    fn bases() -> PathBases {
        PathBases {
            home: Some(PathBuf::from("/Users/example")),
            roots: vec![PathBuf::from("/work/tree"), PathBuf::from("/code/api")],
        }
    }

    fn globs(pattern: &str) -> Vec<String> {
        bases()
            .expand(pattern)
            .into_iter()
            .map(|expanded| expanded.glob)
            .collect()
    }

    #[test]
    fn a_home_pattern_starts_at_your_home() {
        assert_eq!(globs("~/.ssh/**"), ["/Users/example/.ssh/**"]);
    }

    #[test]
    fn an_absolute_pattern_stays_as_written() {
        assert_eq!(globs("/etc/**"), ["/etc/**"]);
    }

    #[test]
    fn a_pattern_with_a_slash_starts_at_each_root() {
        assert_eq!(globs("src/**"), ["/work/tree/src/**", "/code/api/src/**"]);
    }

    #[test]
    fn a_bare_name_matches_in_any_folder() {
        assert_eq!(globs(".env"), ["/work/tree/**/.env", "/code/api/**/.env"]);
    }

    #[test]
    fn glob_characters_in_a_root_are_escaped() {
        let bases = PathBases {
            home: None,
            roots: vec![PathBuf::from("/a[1]")],
        };
        let expanded = bases.expand("src/**");
        assert_eq!(expanded[0].glob, "/a[[]1[]]/src/**");
        assert_eq!(expanded[0].path, "/a[1]/src/**");
    }

    #[test]
    fn resolve_follows_links_and_keeps_missing_parts() {
        let folder = tempfile::tempdir().unwrap();
        let real = folder.path().join("real");
        fs::create_dir(&real).unwrap();
        symlink(&real, folder.path().join("link")).unwrap();
        let resolved = resolve(&folder.path().join("link/new/file.txt"));
        assert_eq!(resolved, real.canonicalize().unwrap().join("new/file.txt"));
    }
}
