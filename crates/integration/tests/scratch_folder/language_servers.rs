use tako_integration::language_servers::{Editor, Fakes, write};
use tako_protocol::language_server::{RunIn, ServerState};

use super::*;

const SERVER: &str = env!("CARGO_BIN_EXE_fake-language-server");
const MANIFEST: &str = "[package]\nname = \"trip\"\n";

fn code_in_a_new_scratch_folder(editor: &mut Editor) -> PathBuf {
    let app = editor.arms.takod.connect_as(ClientKind::App);
    let opened = app.open_new_session(Vec::new(), None).unwrap();
    let folder = opened.scratch.unwrap();
    write(&folder, "Cargo.toml", MANIFEST);
    write(&folder, "src/main.rs", "fn main() {}\n");
    editor.arms.session = opened.session;
    folder.join("src/main.rs")
}

#[test]
fn one_answer_counts_for_every_scratch_folder_and_never_for_the_codes_scripts() {
    let fakes = Fakes {
        server: Path::new(SERVER),
        agent: Path::new(FAKE_AGENT),
    };
    let yours = tempfile::tempdir().unwrap();
    let mut editor = Editor::open(&fakes, yours.path());
    let first = code_in_a_new_scratch_folder(&mut editor);
    assert_eq!(editor.open_text(&first).state, ServerState::Ask);
    let digest = editor.choices(&first).digest;
    let scripts = editor.choose_with(&first, RunIn::YourFolder, RunIn::YourFolder, digest);
    assert_eq!(rpc_error(scripts).code, code::INVALID_PARAMS);
    editor.choose(&first, RunIn::YourFolder, RunIn::Off);
    editor.next_state(ServerState::Running);
    let kept = editor.home().join("repos/scratch/settings.yaml");
    let kept = fs::read_to_string(kept).unwrap();
    assert!(kept.contains("run_in: your_folder"), "{kept}");

    let second = code_in_a_new_scratch_folder(&mut editor);
    let choices = editor.choices(&second);
    assert_eq!(choices.run_in, Some(RunIn::YourFolder));
    assert_eq!(choices.repo_code, Some(RunIn::Off));
    assert!(!choices.has_repo);
    editor.open_running(&second);

    write(yours.path(), "Cargo.toml", MANIFEST);
    write(yours.path(), "src/main.rs", "fn main() {}\n");
    let app = editor.arms.takod.connect_as(ClientKind::App);
    let opened = app.open_session(vec![yours.path().to_path_buf()]).unwrap();
    editor.arms.session = opened.session;
    let in_yours = editor.choices(&yours.path().join("src/main.rs"));
    assert_eq!(in_yours.run_in, None);
}
