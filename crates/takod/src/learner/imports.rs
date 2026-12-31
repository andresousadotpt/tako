use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use super::folders::is_folder;

const LONGEST_FILE: u64 = 512 * 1024;
const QUOTES: [char; 3] = ['"', '\'', '`'];
const RUST_ROOT: &str = "crate::";
const RUST: &str = ".rs";

pub struct CodeFile<'a> {
    pub node: usize,
    pub path: &'a str,
}

pub fn between(folder: &Path, files: &[CodeFile]) -> BTreeSet<(usize, usize)> {
    let mut links = BTreeSet::new();
    for file in files.iter().filter(|file| !is_folder(file.path)) {
        let Some(text) = text_of(&folder.join(file.path)) else {
            continue;
        };
        let named = names_in(&text, file.path);
        let others = files.iter().filter(|other| other.node != file.node);
        let imported = others.filter(|other| named.iter().any(|name| is_named(name, other.path)));
        for other in imported {
            links.insert((file.node.min(other.node), file.node.max(other.node)));
        }
    }
    links
}

fn text_of(path: &Path) -> Option<String> {
    let kind = fs::symlink_metadata(path).ok()?;
    if !kind.is_file() || kind.len() > LONGEST_FILE {
        return None;
    }
    fs::read_to_string(path).ok()
}

fn names_in(text: &str, path: &str) -> BTreeSet<String> {
    let here = path.rfind('/').map_or("", |end| &path[..end]);
    let quoted = text.split(QUOTES).filter(|own| own.starts_with('.'));
    let mut names: BTreeSet<String> = quoted.filter_map(|own| joined(here, own)).collect();
    if path.ends_with(RUST) {
        names.extend(rust_names(text, path));
    }
    names
}

fn joined(folder: &str, relative: &str) -> Option<String> {
    let mut parts: Vec<&str> = folder.split('/').filter(|part| !part.is_empty()).collect();
    for part in relative.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            name => parts.push(name),
        }
    }
    Some(parts.join("/"))
}

fn rust_names(text: &str, path: &str) -> BTreeSet<String> {
    let Some(root) = path.find("src/").map(|at| &path[..at + "src".len()]) else {
        return BTreeSet::new();
    };
    let is_a_name = |own: char| own.is_alphanumeric() || own == '_' || own == ':';
    let uses = text.split(RUST_ROOT).skip(1);
    uses.flat_map(|rest| {
        let end = rest.find(|own| !is_a_name(own)).unwrap_or(rest.len());
        let parts = rest[..end].split("::").filter(|part| !part.is_empty());
        let mut place = root.to_string();
        parts
            .map(|part| {
                place.push('/');
                place.push_str(part);
                place.clone()
            })
            .collect::<Vec<_>>()
    })
    .collect()
}

fn is_named(name: &str, path: &str) -> bool {
    if is_folder(path) {
        return name.starts_with(path) || name == path.trim_end_matches('/');
    }
    let with_an_end = path.strip_prefix(name).unwrap_or(path);
    let is_the_folders_own_file =
        with_an_end.starts_with("/index.") || with_an_end.starts_with("/mod.");
    let is_the_file = with_an_end.starts_with('.') && !with_an_end[1..].contains('/');
    path == name || is_the_file || is_the_folders_own_file || without_js(name, path)
}

fn without_js(name: &str, path: &str) -> bool {
    let stem = |own: &str| own.strip_suffix(".js").map(str::to_string);
    stem(name).is_some_and(|name| {
        let end = path.strip_prefix(&name);
        end.is_some_and(|end| end == ".ts" || end == ".tsx")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn links(files: &[(&str, &str)], nodes: &[&str]) -> Vec<(usize, usize)> {
        let folder = tempfile::tempdir().unwrap();
        for (path, text) in files {
            let path = folder.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        let nodes = nodes.iter().enumerate();
        let nodes: Vec<CodeFile> = nodes.map(|(node, path)| CodeFile { node, path }).collect();
        between(folder.path(), &nodes).into_iter().collect()
    }

    #[test]
    fn a_relative_import_links_two_files() {
        let files = [
            ("src/sync/client.ts", "import { wait } from '../lib/net'"),
            ("src/sync/queue.ts", "import { send } from \"./client.js\""),
            ("src/lib/net.ts", "import fs from 'fs'"),
            (
                "src/lib/net-old.ts",
                "import x from '../../../../etc/passwd'",
            ),
        ];
        let nodes = [
            "src/sync/client.ts",
            "src/sync/queue.ts",
            "src/lib/net.ts",
            "src/lib/net-old.ts",
        ];
        assert_eq!(links(&files, &nodes), [(0, 1), (0, 2)]);
        assert_eq!(links(&files, &["src/sync/client.ts", "src/lib/"]), [(0, 1)]);
    }

    #[test]
    fn a_rust_path_links_two_files() {
        let files = [
            (
                "crates/app/src/page.rs",
                "use crate::parts::{button, tag};\nuse crate::theme::Palette;",
            ),
            ("crates/app/src/theme/mod.rs", ""),
            ("crates/app/src/themes.rs", ""),
        ];
        let nodes = files.map(|(path, _)| path);
        assert_eq!(links(&files, &nodes), [(0, 1)]);
    }
}
