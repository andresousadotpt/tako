use std::fs;
use std::path::Path;

use tako_integration::arms::Arms;
use tako_integration::git::repo_with_readme;
use tako_integration::{TestTakod, next_notification_named};
use tako_protocol::definition::DefinitionPlace;
use tako_protocol::loop_file::{LoopFile, LoopFileContent};
use tako_protocol::method;
use tako_protocol::types::ClientKind;
use tako_testkit::TempHome;

const DEFAULT_LOOPS: usize = 6;

fn write_loop(folder: &Path, name: &str, arm: &str) {
    fs::create_dir_all(folder).unwrap();
    let text = format!("name: {name}\nstages:\n    - stage: review\n      arms: [{arm}]\n");
    fs::write(folder.join(format!("{name}.yaml")), text).unwrap();
}

fn last(files: &[LoopFile]) -> &LoopFile {
    files.last().unwrap()
}

#[test]
fn a_saved_loop_shows_with_no_restart() {
    let takod = TestTakod::start_in(TempHome::new(), |_| {});
    let app = takod.connect_as(ClientKind::App);
    assert_eq!(
        app.list_loops(Vec::new()).unwrap().files.len(),
        DEFAULT_LOOPS
    );

    write_loop(&takod.home().join("loops"), "quick-review", "reviewer");
    next_notification_named(&app, method::LOOP_CHANGED);

    let files = app.list_loops(Vec::new()).unwrap().files;
    assert_eq!(files.len(), DEFAULT_LOOPS + 1);
    assert_eq!(last(&files).name, "quick-review");
    assert!(matches!(last(&files).content, LoopFileContent::Loop(_)));
}

#[test]
fn a_repos_loop_waits_for_your_trust_and_says_which_arm_is_missing() {
    let repo = repo_with_readme("# api\n");
    let folder = repo.path().to_path_buf();
    write_loop(&folder.join(".tako/loops"), "careful", "reveiwer");
    let takod = TestTakod::start_in(TempHome::new(), |_| {});
    let arms = Arms::open(takod, &[repo.path()]);
    let list = || arms.app.list_loops(vec![folder.clone()]).unwrap().files;
    assert_eq!(list().len(), DEFAULT_LOOPS);

    let report = arms.app.get_repo_trust(repo.path()).unwrap();
    arms.app
        .set_repo_trust(repo.path(), &report.digest)
        .unwrap();

    let files = list();
    assert!(matches!(
        &last(&files).place,
        DefinitionPlace::Repo { folder: listed, .. } if *listed == folder
    ));
    let LoopFileContent::Error(error) = &last(&files).content else {
        panic!("the loop has no error: {:?}", last(&files));
    };
    assert_eq!(error.message, "No arm is named reveiwer.");
    assert_eq!(error.line, Some(4));
}

#[test]
fn tako_check_reads_loop_files() {
    let repo = repo_with_readme("# api\n");
    write_loop(&repo.path().join(".tako/loops"), "careful", "reveiwer");
    let takod = TestTakod::start_in(TempHome::new(), |_| {});
    let app = takod.connect_as(ClientKind::App);
    let found = app.check_files(vec![repo.path().to_path_buf()]).unwrap();
    let file = repo.path().join(".tako/loops/careful.yaml");
    assert!(found.checked.contains(&file), "{:?}", found.checked);
    assert_eq!(found.errors[0].message, "No arm is named reveiwer.");
}
