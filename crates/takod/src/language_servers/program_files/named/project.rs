use std::path::Path;

use serde_json::Value;

use super::{Named, Unreadable, command, relative_to, variables};

const SYSROOTS: [&str; 2] = ["sysroot", "sysroot_src"];
const SYSROOT_PROJECT: &str = "sysroot_project";
const CRATES: &str = "crates";
const PROC_MACRO: &str = "proc_macro_dylib_path";
const ENV: &str = "env";
const RUNNABLES: &str = "runnables";
const PROGRAM: &str = "program";
const ARGUMENTS: &str = "args";

pub fn read(text: &str, base: &Path) -> Result<Vec<Named>, Unreadable> {
    let project = serde_json::from_str(text).map_err(|_| Unreadable)?;
    Ok(in_project(&project, base))
}

fn in_project(project: &Value, base: &Path) -> Vec<Named> {
    let sysroots = SYSROOTS
        .iter()
        .filter_map(|name| file(&project[name], base));
    let crates = items(&project[CRATES]).flat_map(|package| in_crate(package, base));
    let runnables = items(&project[RUNNABLES]).flat_map(|runnable| in_runnable(runnable, base));
    let mut named: Vec<Named> = sysroots.chain(crates).chain(runnables).collect();
    let nested = &project[SYSROOT_PROJECT];
    if nested.is_object() {
        named.extend(in_project(nested, base));
    }
    named
}

fn in_crate(package: &Value, base: &Path) -> Vec<Named> {
    let variables = package[ENV].as_object().into_iter().flatten();
    variables
        .filter_map(|(name, value)| Some((name, value.as_str()?)))
        .flat_map(|(name, value)| variables::read(name, value, base))
        .chain(file(&package[PROC_MACRO], base))
        .collect()
}

fn in_runnable(runnable: &Value, base: &Path) -> Vec<Named> {
    let words: Vec<String> = [&runnable[PROGRAM]]
        .into_iter()
        .chain(items(&runnable[ARGUMENTS]))
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect();
    command(&words, |program| relative_to(base, program))
}

fn file(path: &Value, base: &Path) -> Option<Named> {
    path.as_str().map(|path| Named::Program(base.join(path)))
}

fn items(list: &Value) -> impl Iterator<Item = &Value> {
    list.as_array().into_iter().flatten()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde_json::json;

    use super::*;

    fn named(project: Value) -> Vec<Named> {
        read(&project.to_string(), Path::new("/repos/api")).unwrap()
    }

    fn program(path: &str) -> Named {
        Named::Program(PathBuf::from(path))
    }

    #[test]
    fn a_project_with_only_code_names_no_program() {
        let project = json!({
            "crates": [{ "root_module": "src/lib.rs", "env": { "RUST_LOG": "debug" } }],
            "runnables": [{ "program": "bazel", "args": ["test", "{label}"] }],
        });
        assert_eq!(named(project), []);
    }

    #[test]
    fn each_place_for_a_program_is_read() {
        let project = json!({
            "sysroot": "rust",
            "sysroot_project": { "crates": [{ "proc_macro_dylib_path": "/opt/a.dylib" }] },
            "crates": [{ "proc_macro_dylib_path": "b.dylib", "env": { "PATH": "/opt/bin" } }],
            "runnables": [{ "program": "tools/check", "args": [] }],
        });
        let expected = [
            program("/repos/api/rust"),
            program("/opt/bin"),
            program("/repos/api/b.dylib"),
            program("/repos/api/tools/check"),
            program("/opt/a.dylib"),
        ];
        assert_eq!(named(project), expected);
    }

    #[test]
    fn a_project_tako_cant_read_is_an_error() {
        assert_eq!(read("{", Path::new("/repos/api")), Err(Unreadable));
    }
}
