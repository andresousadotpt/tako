use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use globset::{GlobBuilder, GlobMatcher};
use lsp_types::{
    DidChangeWatchedFilesRegistrationOptions, FileChangeType, FileEvent, GlobPattern, OneOf,
    RegistrationParams, UnregistrationParams, Url,
};

const WATCHED_FILES: &str = "workspace/didChangeWatchedFiles";

#[derive(Debug)]
struct Pattern {
    base: PathBuf,
    glob: GlobMatcher,
}

impl Pattern {
    fn new(folder: &Path, pattern: GlobPattern) -> Option<Pattern> {
        let (base, pattern) = match pattern {
            GlobPattern::String(pattern) => (folder.to_path_buf(), pattern),
            GlobPattern::Relative(relative) => (base_of(relative.base_uri)?, relative.pattern),
        };
        let glob = GlobBuilder::new(&pattern)
            .literal_separator(true)
            .empty_alternates(true)
            .build()
            .inspect_err(|error| tracing::warn!(%error, "a server watches a broken pattern"))
            .ok()?
            .compile_matcher();
        Some(Pattern { base, glob })
    }

    fn matches(&self, path: &Path) -> bool {
        self.glob.is_match(path)
            || path
                .strip_prefix(&self.base)
                .is_ok_and(|inside| self.glob.is_match(inside))
    }
}

fn base_of(base: OneOf<lsp_types::WorkspaceFolder, Url>) -> Option<PathBuf> {
    let url = match base {
        OneOf::Left(folder) => folder.uri,
        OneOf::Right(url) => url,
    };
    url.to_file_path().ok()
}

#[derive(Debug, Default)]
pub struct WatchedFiles {
    registered: BTreeMap<String, Vec<Pattern>>,
}

impl WatchedFiles {
    pub fn register(&mut self, folder: &Path, params: RegistrationParams) {
        for registration in params.registrations {
            if registration.method != WATCHED_FILES {
                continue;
            }
            let options: Option<DidChangeWatchedFilesRegistrationOptions> = registration
                .register_options
                .and_then(|options| serde_json::from_value(options).ok());
            let patterns = options
                .into_iter()
                .flat_map(|options| options.watchers)
                .filter_map(|watcher| Pattern::new(folder, watcher.glob_pattern))
                .collect();
            self.registered.insert(registration.id, patterns);
        }
    }

    pub fn unregister(&mut self, params: &UnregistrationParams) {
        for registration in &params.unregisterations {
            self.registered.remove(&registration.id);
        }
    }

    pub fn events(&self, changes: &[(PathBuf, FileChangeType)]) -> Vec<FileEvent> {
        changes
            .iter()
            .filter(|(path, _)| self.has(path))
            .filter_map(|(path, change)| {
                Some(FileEvent::new(Url::from_file_path(path).ok()?, *change))
            })
            .collect()
    }

    fn has(&self, path: &Path) -> bool {
        self.registered
            .values()
            .flatten()
            .any(|pattern| pattern.matches(path))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn registered(id: &str, watchers: serde_json::Value) -> RegistrationParams {
        serde_json::from_value(json!({
            "registrations": [{
                "id": id,
                "method": WATCHED_FILES,
                "registerOptions": { "watchers": watchers },
            }],
        }))
        .unwrap()
    }

    fn changed(files: &WatchedFiles, path: &str) -> bool {
        let change = (PathBuf::from(path), FileChangeType::CHANGED);
        !files.events(&[change]).is_empty()
    }

    #[test]
    fn only_files_the_server_asked_for_are_sent() {
        let mut files = WatchedFiles::default();
        let watchers = json!([
            { "globPattern": "**/*.{ts,tsx}" },
            { "globPattern": "/repos/api/node_modules/*/package.json" },
            { "globPattern": { "baseUri": "file:///repos/shared", "pattern": "*.json" } },
        ]);
        files.register(Path::new("/repos/api"), registered("1", watchers));
        assert!(changed(&files, "/repos/api/src/a.ts"));
        assert!(changed(&files, "/repos/api/node_modules/zod/package.json"));
        assert!(changed(&files, "/repos/shared/tsconfig.json"));
        assert!(!changed(&files, "/repos/shared/deep/tsconfig.json"));
        assert!(!changed(&files, "/repos/api/README.md"));
    }

    #[test]
    fn a_registration_ends() {
        let mut files = WatchedFiles::default();
        let watchers = json!([{ "globPattern": "**/*.ts" }]);
        files.register(Path::new("/repos/api"), registered("1", watchers));
        let ended = serde_json::from_value(json!({
            "unregisterations": [{ "id": "1", "method": WATCHED_FILES }],
        }));
        files.unregister(&ended.unwrap());
        assert!(!changed(&files, "/repos/api/a.ts"));
    }

    #[test]
    fn a_broken_pattern_is_left_out() {
        let mut files = WatchedFiles::default();
        let watchers = json!([{ "globPattern": "{" }, { "globPattern": "*.ts" }]);
        files.register(Path::new("/repos/api"), registered("1", watchers));
        assert!(changed(&files, "/repos/api/a.ts"));
    }
}
