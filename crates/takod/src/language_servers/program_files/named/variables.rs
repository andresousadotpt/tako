use std::path::Path;

use super::flags;
use super::{
    Named, absolute, command, if_it_looks_like_a_path, if_its_a_program,
    relative_to_an_unknown_folder, split_words,
};

const PROGRAMS: [&str; 22] = [
    "AR",
    "BROWSER",
    "CARGO",
    "CARGO_BUILD_RUSTC",
    "CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER",
    "CARGO_BUILD_RUSTC_WRAPPER",
    "CARGO_BUILD_RUSTDOC",
    "CARGO_DOC_BROWSER",
    "CC",
    "CXX",
    "GIT_ASKPASS",
    "GIT_SSH",
    "GIT_SSH_COMMAND",
    "LD",
    "RUSTC",
    "RUSTC_WORKSPACE_WRAPPER",
    "RUSTC_WRAPPER",
    "RUSTDOC",
    "RUSTFMT",
    "RUSTUP",
    "RUSTUP_TOOLCHAIN",
    "SSH_ASKPASS",
];
const CARGO: &str = "CARGO_";
const CARGO_PROGRAM_ENDINGS: [&str; 4] = [
    "_LINKER",
    "_RUNNER",
    "_CREDENTIAL_PROVIDER",
    "_CREDENTIAL_PROVIDERS",
];
const CREDENTIAL_ALIAS: &str = "CARGO_CREDENTIAL_ALIAS_";
const CODEGEN_BACKEND: &str = "_CODEGEN_BACKEND";
const BUILD_TARGET: &str = "CARGO_BUILD_TARGET";
const FLAG_ENDINGS: [&str; 2] = ["RUSTFLAGS", "RUSTDOCFLAGS"];
const FLAG_SEPARATOR: char = '\u{1f}';
const SEARCHED: [&str; 11] = [
    "BASH_ENV",
    "CARGO_HOME",
    "COMPILER_PATH",
    "DEVELOPER_DIR",
    "GIT_EXEC_PATH",
    "HOME",
    "PATH",
    "PYTHONPATH",
    "RUSTUP_HOME",
    "RUST_TARGET_PATH",
    "XDG_CONFIG_HOME",
];
const SEARCHED_STARTS: [&str; 3] = ["DYLD_", "GIT_CONFIG", "LD_"];

pub fn read(name: &str, value: &str, base: &Path) -> Vec<Named> {
    let with_its_name = |named| match named {
        Named::Unclear(_) => Named::Unclear(format!("{name}={value}")),
        known => known,
    };
    in_value(name, value, base)
        .into_iter()
        .map(with_its_name)
        .collect()
}

fn in_value(name: &str, value: &str, base: &Path) -> Vec<Named> {
    if names_a_program(name) {
        command(&split_words(value), relative_to_an_unknown_folder)
    } else if FLAG_ENDINGS.iter().any(|ending| name.ends_with(ending)) {
        let words: Vec<String> = value
            .split(|letter: char| letter.is_whitespace() || letter == FLAG_SEPARATOR)
            .filter(|word| !word.is_empty())
            .map(str::to_string)
            .collect();
        flags::read(&words)
    } else if is_searched(name) {
        value.split(':').map(absolute).collect()
    } else if name == BUILD_TARGET {
        let spec = Some(value).filter(|target| flags::is_a_spec(target));
        spec.map(absolute).into_iter().collect()
    } else if name.starts_with(CARGO) && name.ends_with(CODEGEN_BACKEND) {
        if_it_looks_like_a_path(value).into_iter().collect()
    } else {
        if_its_a_program(base, value)
    }
}

fn names_a_program(name: &str) -> bool {
    PROGRAMS.contains(&name)
        || name.starts_with(CREDENTIAL_ALIAS)
        || (name.starts_with(CARGO)
            && CARGO_PROGRAM_ENDINGS
                .iter()
                .any(|ending| name.ends_with(ending)))
}

fn is_searched(name: &str) -> bool {
    SEARCHED.contains(&name) || SEARCHED_STARTS.iter().any(|start| name.starts_with(start))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn named(name: &str, value: &str) -> Vec<Named> {
        read(name, value, Path::new("/repos/api"))
    }

    fn program(path: &str) -> Named {
        Named::Program(PathBuf::from(path))
    }

    fn unclear(text: &str) -> Named {
        Named::Unclear(text.to_string())
    }

    #[test]
    fn a_variable_that_picks_a_program_names_it() {
        for name in [
            "RUSTC_WRAPPER",
            "CARGO_BUILD_RUSTC",
            "CARGO_TARGET_X86_64_APPLE_DARWIN_RUNNER",
            "CARGO_REGISTRIES_ACME_CREDENTIAL_PROVIDER",
            "CARGO_CREDENTIAL_ALIAS_ACME",
            "RUSTUP_TOOLCHAIN",
            "GIT_SSH_COMMAND",
        ] {
            assert_eq!(named(name, "/opt/x"), [program("/opt/x")], "{name}");
            assert_eq!(
                named(name, "tools/x"),
                [unclear(&format!("{name}=tools/x"))]
            );
            assert_eq!(named(name, "sccache"), [], "{name}");
            assert_eq!(named(name, ""), [], "{name}");
        }
    }

    #[test]
    fn a_folder_that_programs_come_from_must_be_a_full_path() {
        for name in ["PATH", "CARGO_HOME", "DYLD_LIBRARY_PATH", "LD_PRELOAD"] {
            let expected = [program("/opt/a"), program("/opt/b")];
            assert_eq!(named(name, "/opt/a:/opt/b"), expected, "{name}");
            assert_eq!(named(name, "tools"), [unclear(&format!("{name}=tools"))]);
        }
        assert!(named("PATH", "/opt/a:$PATH").contains(&unclear("PATH=/opt/a:$PATH")));
    }

    #[test]
    fn a_variable_with_flags_is_read_like_the_flags() {
        for name in ["RUSTFLAGS", "CARGO_BUILD_RUSTFLAGS"] {
            assert_eq!(named(name, "-C linker=/opt/x"), [program("/opt/x")]);
            assert_eq!(named(name, "-D warnings"), []);
        }
        let encoded = named("CARGO_ENCODED_RUSTFLAGS", "-C\u{1f}linker=/opt/x");
        assert_eq!(encoded, [program("/opt/x")]);
        let target = named("CARGO_BUILD_TARGET", "a.json");
        assert_eq!(target, [unclear("CARGO_BUILD_TARGET=a.json")]);
        let backend = named("CARGO_PROFILE_DEV_CODEGEN_BACKEND", "a.dylib");
        let expected = unclear("CARGO_PROFILE_DEV_CODEGEN_BACKEND=a.dylib");
        assert_eq!(backend, [expected]);
    }

    #[test]
    fn any_other_variable_counts_only_when_it_points_to_a_program() {
        assert_eq!(named("RUST_LOG", "debug"), []);
        assert_eq!(
            named("PROTOC", "tools/protoc"),
            vec![Named::MaybeProgram(PathBuf::from("/repos/api/tools/protoc")); 2]
        );
    }
}
