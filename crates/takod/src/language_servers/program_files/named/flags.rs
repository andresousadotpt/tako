use super::{Named, absolute, if_it_looks_like_a_path, relative_to_an_unknown_folder};

const HAVE_NO_PROGRAM: [&str; 24] = [
    "-A",
    "-D",
    "-F",
    "-W",
    "-l",
    "--allow",
    "--cap-lints",
    "--cfg",
    "--check-cfg",
    "--crate-version",
    "--default-theme",
    "--deny",
    "--edition",
    "--extend-css",
    "--forbid",
    "--force-warn",
    "--html-after-content",
    "--html-before-content",
    "--html-in-header",
    "--remap-path-prefix",
    "--theme",
    "--theme-checker",
    "--warn",
    "--color",
];
const CODEGEN_WITH_NO_PROGRAM: [&str; 9] = [
    "extra-filename",
    "incremental",
    "metadata",
    "profile-generate",
    "profile-use",
    "remark",
    "save-temps",
    "target-cpu",
    "target-feature",
];
const LOAD_FROM_A_FOLDER: [&str; 3] = ["-L", "--extern", "--sysroot"];
const CODEGEN: [&str; 2] = ["-C", "--codegen"];
const UNSTABLE: &str = "-Z";
const TARGET: &str = "--target";
const LINKER_PROGRAMS: [&str; 2] = ["-fuse-ld=", "--ld-path="];
const LINKER_DATA: [&str; 4] = ["-F", "-L", "-T", "-l"];
const RUN_PATH: &str = "-rpath";
const PARTS_OF_A_PLUGIN_OPTION: [&str; 6] = [
    "config",
    "load",
    "lto_library",
    "plugin",
    "specs",
    "wrapper",
];

pub fn read(words: &[String]) -> Vec<Named> {
    let mut named = Vec::new();
    let mut words = words.iter().map(String::as_str);
    while let Some(word) = words.next() {
        let (name, attached) = split_name(word);
        let mut value = || attached.or_else(|| words.next()).unwrap_or_default();
        if HAVE_NO_PROGRAM.contains(&name) {
            value();
        } else if CODEGEN.contains(&name) {
            named.extend(codegen(value()));
        } else if name == UNSTABLE {
            named.extend(unstable(value()));
        } else if name == TARGET {
            named.extend(
                Some(value())
                    .filter(|target| is_a_spec(target))
                    .map(absolute),
            );
        } else if LOAD_FROM_A_FOLDER.contains(&name) {
            let folder = after_the_kind(value());
            named.extend(
                Some(folder)
                    .filter(|folder| !folder.is_empty())
                    .map(absolute),
            );
        } else if word.starts_with('@') || (attached.is_some() && !word.starts_with("--")) {
            named.push(Named::Unclear(word.to_string()));
        } else {
            named.extend(if_it_looks_like_a_path(attached.unwrap_or(word)));
        }
    }
    named
}

pub fn is_a_spec(target: &str) -> bool {
    target.ends_with(".json")
}

fn split_name(word: &str) -> (&str, Option<&str>) {
    if word.starts_with("--") {
        return word
            .split_once('=')
            .map_or((word, None), |(name, value)| (name, Some(value)));
    }
    match word.split_at_checked(2) {
        Some((name, value)) if word.starts_with('-') && !value.is_empty() => (name, Some(value)),
        _ => (word, None),
    }
}

fn after_the_kind(value: &str) -> &str {
    value.rsplit_once('=').map_or(value, |(_, path)| path)
}

fn codegen(option: &str) -> Vec<Named> {
    let (name, value) = option.split_once('=').unwrap_or((option, ""));
    let name = name.replace('_', "-");
    match name.as_str() {
        "linker" | "dlltool" => relative_to_an_unknown_folder(value).into_iter().collect(),
        "link-arg" => linker_words(&[value]),
        "link-args" => linker_words(&value.split_whitespace().collect::<Vec<_>>()),
        "llvm-args" => loads_a_plugin(value).into_iter().collect(),
        name if CODEGEN_WITH_NO_PROGRAM.contains(&name) => Vec::new(),
        _ => if_it_looks_like_a_path(value).into_iter().collect(),
    }
}

fn unstable(option: &str) -> Option<Named> {
    let (name, value) = option.split_once('=').unwrap_or((option, ""));
    loads_a_plugin(name).or_else(|| if_it_looks_like_a_path(value))
}

fn loads_a_plugin(text: &str) -> Option<Named> {
    PARTS_OF_A_PLUGIN_OPTION
        .iter()
        .any(|part| text.contains(part))
        .then(|| Named::Unclear(text.to_string()))
}

fn linker_words(words: &[&str]) -> Vec<Named> {
    let mut named = Vec::new();
    for word in words {
        let mut pieces = word.split(',');
        while let Some(piece) = pieces.next() {
            if piece == RUN_PATH {
                pieces.next();
            } else {
                named.extend(linker_word(piece));
            }
        }
    }
    named
}

fn linker_word(word: &str) -> Option<Named> {
    let program = LINKER_PROGRAMS
        .iter()
        .find_map(|name| word.strip_prefix(name));
    if let Some(program) = program {
        return relative_to_an_unknown_folder(program);
    }
    if word.starts_with('@') || word.starts_with("-B") {
        return Some(Named::Unclear(word.to_string()));
    }
    if word.starts_with(RUN_PATH) || LINKER_DATA.iter().any(|name| word.starts_with(name)) {
        return None;
    }
    loads_a_plugin(word).or_else(|| if_it_looks_like_a_path(after_the_kind(word)))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::super::split_words;
    use super::*;

    fn named(flags: &str) -> Vec<Named> {
        read(&split_words(flags))
    }

    #[test]
    fn flags_that_only_change_the_code_name_no_program() {
        for flags in [
            "-D warnings -Wunused --cap-lints=allow",
            "--cfg tokio_unstable --check-cfg cfg(foo,values(\"a/b\"))",
            "-C target-cpu=native -Ctarget-feature=+sse4.2 -Copt-level=3",
            "-g -O --remap-path-prefix src/a=b",
            "-Zshare-generics=y -Z threads=8 -Zcodegen-backend=cranelift",
            "--html-in-header docs/katex.html --cfg docsrs",
            "",
        ] {
            assert_eq!(named(flags), [], "{flags}");
        }
    }

    #[test]
    fn a_linker_from_your_path_names_no_program() {
        for flags in [
            "-C linker=clang -C link-arg=-fuse-ld=mold",
            "-Clink-arg=-Wl,-rpath,$ORIGIN/../lib",
            "-Clink-arg=-Wl,-rpath=@loader_path/../lib",
            "-C link-args=-undefined -C link-arg=dynamic_lookup",
            "-C link-arg=-Tlink.x -C link-arg=-lz -Clink-arg=-L/opt/lib",
        ] {
            assert_eq!(named(flags), [], "{flags}");
        }
    }

    #[test]
    fn a_program_with_a_full_path_is_named() {
        for flags in [
            "-C linker=/opt/x",
            "-Clinker=/opt/x",
            "--codegen linker=/opt/x",
            "--codegen=linker=/opt/x",
            "-Clink-arg=-fuse-ld=/opt/x",
            "-Clink_arg=--ld-path=/opt/x",
            "-Clinker-plugin-lto=/opt/x",
            "-Zcodegen-backend=/opt/x",
            "-L dependency=/opt/x",
            "--sysroot=/opt/x",
            "--target /opt/x.json",
        ] {
            let path = if flags.ends_with("json") {
                "/opt/x.json"
            } else {
                "/opt/x"
            };
            assert_eq!(
                named(flags),
                [Named::Program(PathBuf::from(path))],
                "{flags}"
            );
        }
    }

    #[test]
    fn a_program_whose_folder_isnt_known_is_unclear() {
        for flags in [
            "-C linker=tools/ld",
            "-Clink-arg=-fuse-ld=./ld",
            "-Clink-arg=-Btools",
            "-Clink-arg=-specs=a",
            "-Clink-arg=-Wl,-plugin,a",
            "-Clink-arg=tools/a.o",
            "-Cllvm-args=-load=a",
            "-Zcodegen-backend=a.dylib",
            "-Zllvm-plugins=a",
            "-L tools",
            "-Ltools",
            "--sysroot tools",
            "--extern a=a.dylib",
            "--target board.json",
            "--test-runtool tools/run",
            "@flags",
            "-gLtools",
        ] {
            assert!(
                matches!(named(flags).as_slice(), [Named::Unclear(value)] if !value.is_empty()),
                "{flags}"
            );
        }
    }
}
