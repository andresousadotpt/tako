use std::path::Path;

use toml::{Table, Value};

use super::{Named, command, flags, if_it_looks_like_a_path, if_its_a_program, relative_to};
use super::{split_words, variables};

const ALIAS: &str = "alias";
const VALUE: &str = "value";
const RELATIVE: &str = "relative";

pub fn read(config: &Table, base: &Path) -> Vec<Named> {
    config
        .iter()
        .filter(|(name, _)| *name != ALIAS)
        .flat_map(|(name, value)| setting(name, value, base))
        .collect()
}

fn setting(name: &str, value: &Value, base: &Path) -> Vec<Named> {
    match (name, value) {
        ("env" | "rustc-env", Value::Table(variables)) => variables
            .iter()
            .flat_map(|(name, value)| variable(name, value, base))
            .collect(),
        ("credential-alias", Value::Table(aliases)) => aliases
            .values()
            .flat_map(|alias| program_with_arguments(name, alias, base))
            .collect(),
        (_, Value::Table(table)) => read(table, base),
        ("linker" | "rustc" | "rustc-wrapper" | "rustc-workspace-wrapper" | "rustdoc", _) => {
            match value.as_str() {
                Some(program) => relative_to(base, program).into_iter().collect(),
                None => vec![Named::Unclear(name.to_string())],
            }
        }
        ("runner" | "browser" | "credential-provider", _) => {
            program_with_arguments(name, value, base)
        }
        ("global-credential-providers", Value::Array(providers)) => providers
            .iter()
            .flat_map(|provider| program_with_arguments(name, provider, base))
            .collect(),
        ("rustflags" | "rustdocflags" | "rustc-flags", _) => match words(value) {
            Some(words) => flags::read(&words),
            None => vec![Named::Unclear(name.to_string())],
        },
        ("target", _) => targets(value, base),
        ("codegen-backend", Value::String(backend)) => {
            if_it_looks_like_a_path(backend).into_iter().collect()
        }
        _ => other(value, base),
    }
}

fn variable(name: &str, value: &Value, base: &Path) -> Vec<Named> {
    let is_relative = value.get(RELATIVE).and_then(Value::as_bool) == Some(true);
    let text = value.get(VALUE).unwrap_or(value).as_str();
    match text {
        Some(text) if is_relative => {
            variables::read(name, &base.join(text).to_string_lossy(), base)
        }
        Some(text) => variables::read(name, text, base),
        None => Vec::new(),
    }
}

fn program_with_arguments(name: &str, value: &Value, base: &Path) -> Vec<Named> {
    match words(value) {
        Some(words) => command(&words, |program| relative_to(base, program)),
        None => vec![Named::Unclear(name.to_string())],
    }
}

fn targets(value: &Value, base: &Path) -> Vec<Named> {
    words(value)
        .into_iter()
        .flatten()
        .filter(|target| flags::is_a_spec(target))
        .map(|spec| Named::Program(base.join(spec)))
        .collect()
}

fn other(value: &Value, base: &Path) -> Vec<Named> {
    match value {
        Value::String(text) => if_its_a_program(base, text),
        Value::Array(values) => values.iter().flat_map(|value| other(value, base)).collect(),
        Value::Table(table) => read(table, base),
        _ => Vec::new(),
    }
}

fn words(value: &Value) -> Option<Vec<String>> {
    match value {
        Value::String(text) => Some(split_words(text)),
        Value::Array(values) => values
            .iter()
            .map(|value| value.as_str().map(str::to_string))
            .collect(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn named(config: &str) -> Vec<Named> {
        read(&config.parse().unwrap(), Path::new("/repos/api"))
    }

    #[test]
    fn a_config_with_plain_settings_names_no_program() {
        for config in [
            "[build]\njobs = 1\ntarget-dir = 'target'\ntarget = 'x86_64-apple-darwin'",
            "[build]\nrustc-wrapper = 'sccache'\nrustflags = ['-D', 'warnings']",
            "[build]\nrustc-wrapper = ''",
            "[alias]\nxtask = 'run --package xtask --'",
            "[target.x86_64-apple-darwin]\nrustflags = '-C target-cpu=native'",
            "[registry]\nglobal-credential-providers = ['cargo:token', 'acme-login']",
            "[env]\nRUST_LOG = 'debug'\nLIMIT = { value = 'a', force = true }",
        ] {
            assert_eq!(named(config), [], "{config}");
        }
    }

    #[test]
    fn each_setting_that_picks_a_program_is_read_from_the_folder_above_the_config() {
        for config in [
            "build.rustc = 'tools/x'",
            "build.rustc-wrapper = 'tools/x'",
            "build.rustc-workspace-wrapper = 'tools/x'",
            "build.rustdoc = 'tools/x'",
            "target.x86_64-apple-darwin.linker = 'tools/x'",
            "target.'cfg(unix)'.linker = 'tools/x'",
            "target.thumbv8m.base-none-eabi.linker = 'tools/x'",
            "target.x86_64-apple-darwin.runner = 'tools/x --fast'",
            "target.'cfg(unix)'.runner = ['tools/x', '--fast']",
            "host.linker = 'tools/x'",
            "host.x86_64-apple-darwin.runner = 'tools/x'",
            "doc.browser = ['tools/x']",
            "credential-alias.acme = 'tools/x'",
            "registry.credential-provider = 'tools/x'",
            "registries.acme.credential-provider = ['tools/x', '--acme']",
            "registry.global-credential-providers = ['cargo:token', 'tools/x']",
            "env.RUSTC = { value = 'tools/x', relative = true }",
            "env.PATH = { value = 'tools/x', relative = true }",
        ] {
            let expected = [Named::Program(PathBuf::from("/repos/api/tools/x"))];
            assert_eq!(named(config), expected, "{config}");
        }
        assert_eq!(
            named("build.target = ['aarch64-apple-darwin', 'board.json']"),
            [Named::Program(PathBuf::from("/repos/api/board.json"))]
        );
    }

    #[test]
    fn a_setting_tako_cant_follow_is_unclear() {
        for config in [
            "build.rustc = 1",
            "build.rustflags = ['-C', 'linker=tools/x']",
            "target.'cfg(unix)'.rustflags = '-Clinker=tools/x'",
            "target.x86_64-apple-darwin.runner = ['sh', 'x']",
            "target.x86_64-apple-darwin.acme.rustc-env.PATH = 'tools'",
            "profile.dev.codegen-backend = 'x.dylib'",
            "env.RUSTC_WRAPPER = 'tools/x'",
            "env.PATH = 'tools'",
            "env.RUSTFLAGS = { value = '-Clinker=tools/x', force = true }",
        ] {
            assert!(
                matches!(named(config).as_slice(), [Named::Unclear(_)]),
                "{config}"
            );
        }
    }

    #[test]
    fn any_other_path_counts_only_when_its_a_program() {
        let maybe = Named::MaybeProgram(PathBuf::from("/repos/api/tools/x"));
        for config in [
            "new-setting = 'tools/x'",
            "acme.new-setting = ['tools/x']",
            "env.PROTOC = { value = 'tools/x', relative = true }",
        ] {
            let named = named(config);
            assert!(!named.is_empty(), "{config}");
            assert!(named.iter().all(|named| *named == maybe), "{config}");
        }
    }
}
