use std::path::{Path, PathBuf};
use std::time::Duration;

use tako_integration::arms::rpc_error;
use tako_integration::git::repo_with_readme;
use tako_integration::language_servers::{Editor, Fakes, write};
use tako_protocol::code;
use tako_protocol::language_server::{Language, LineRange, NameKind, RunIn};
use tako_testkit::fake_language_server::{CHANGES_THE_COLORS, REFUSES_COLORS};

const COLORS: &str = "textDocument/semanticTokens/range";
const SOON: Duration = Duration::from_millis(500);
const RETRY: &str = "MAX Box wait\n/* 🐙 */ retry(MAX)\n";
const EVERY_LINE: LineRange = LineRange { first: 0, last: 9 };

struct Setup {
    editor: Editor,
    file: PathBuf,
    _repo: tempfile::TempDir,
}

fn setup(path: &str, text: &str) -> Setup {
    let repo = repo_with_readme("# api\n");
    write(repo.path(), path, text);
    let fakes = Fakes {
        server: Path::new(env!("CARGO_BIN_EXE_fake-language-server")),
        agent: Path::new(env!("CARGO_BIN_EXE_fake-agent")),
    };
    let editor = Editor::open(&fakes, repo.path());
    let file = repo.path().join(path);
    editor.choose(&file, RunIn::YourFolder, RunIn::Off);
    editor.open_running(&file);
    Setup {
        editor,
        file,
        _repo: repo,
    }
}

#[test]
fn both_servers_name_types_constants_and_functions_in_the_asked_lines() {
    for path in ["src/retry.rs", "src/retry.ts"] {
        let setup = setup(path, RETRY);
        let shown = |lines| {
            let names = setup.editor.colors(&setup.file, 1, lines).unwrap();
            let names = names.into_iter();
            let names = names.map(|name| {
                let start = name.span.start;
                (start.line, start.column, name.span.end.column, name.kind)
            });
            names.collect::<Vec<_>>()
        };
        let expected = [
            (0, 0, 3, NameKind::Constant),
            (0, 4, 7, NameKind::Type),
            (1, 11, 16, NameKind::Function),
            (1, 17, 20, NameKind::Constant),
        ];
        assert_eq!(shown(EVERY_LINE), expected, "{path}");
        let second = LineRange { first: 1, last: 1 };
        assert_eq!(shown(second), expected[2..], "{path}");
        let server = match Language::of(&setup.file).unwrap() {
            Language::Rust => &setup.editor.rust,
            Language::Typescript => &setup.editor.typescript,
        };
        assert_eq!(server.received(COLORS).len(), 2, "{path}");
    }
}

#[test]
fn a_server_that_refuses_isnt_a_file_with_no_colors() {
    let setup = setup("src/retry.ts", &format!("let a = 1 // {REFUSES_COLORS}\n"));
    let refused = setup.editor.colors(&setup.file, 1, EVERY_LINE);
    assert_eq!(rpc_error(refused).code, code::INTERNAL_ERROR);
    let old = setup.editor.colors(&setup.file, 0, EVERY_LINE);
    assert_eq!(rpc_error(old).code, code::INVALID_PARAMS);
}

#[test]
fn the_app_hears_of_new_colors_only_after_it_asked_for_some() {
    let text = format!("let a = 1 // {CHANGES_THE_COLORS}\n");
    let setup = setup("src/retry.ts", &text);
    setup.editor.edit(&setup.file, 2, (0, 0, "\n")).unwrap();
    assert!(setup.editor.color_changes_within(SOON).is_empty());
    setup.editor.colors(&setup.file, 2, EVERY_LINE).unwrap();
    setup.editor.edit(&setup.file, 3, (0, 0, "\n")).unwrap();
    let heard = setup.editor.color_changes_within(SOON);
    assert_eq!(heard.len(), 1);
    assert_eq!(heard[0].language, Language::Typescript);
    assert!(setup.file.starts_with(&heard[0].worktree));
}
