use std::fs;
use std::path::{Path, PathBuf};

use tako_integration::arms::{Arms, params};
use tako_integration::git::repo_with_readme;
use tako_integration::{TestTakod, next_notification_named};
use tako_protocol::arm_file::{ArmFile, ArmFileContent, ArmFileListParams, ArmTool};
use tako_protocol::definition::DefinitionPlace;
use tako_protocol::method;
use tako_protocol::trust::{RepoTrustNotice, TrustState};
use tako_protocol::types::ClientKind;
use tako_testkit::TempHome;

const DEFAULT_ARMS: usize = 9;

fn write_arm(folder: &Path, name: &str, fields: &str) {
    fs::create_dir_all(folder).unwrap();
    let text = format!("---\nname: {name}\n{fields}---\nCheck the diff.\n");
    fs::write(folder.join(format!("{name}.md")), text).unwrap();
}

fn in_folders(folders: Vec<PathBuf>) -> ArmFileListParams {
    ArmFileListParams {
        folders,
        session: None,
    }
}

fn named<'a>(files: &'a [ArmFile], name: &str) -> Vec<&'a ArmFile> {
    files.iter().filter(|file| file.name == name).collect()
}

#[test]
fn a_saved_arm_shows_with_no_restart() {
    let takod = TestTakod::start_in(TempHome::new(), |_| {});
    let app = takod.connect_as(ClientKind::App);
    let before = app.list_arm_files(&in_folders(Vec::new())).unwrap().files;
    assert_eq!(before.len(), DEFAULT_ARMS);

    write_arm(
        &takod.home().join("arms"),
        "reviewer",
        "tools: [read, run]\n",
    );
    next_notification_named(&app, method::ARM_FILE_CHANGED);

    let after = app.list_arm_files(&in_folders(Vec::new())).unwrap().files;
    let reviewers = named(&after, "reviewer");
    assert_eq!(reviewers.len(), 2);
    assert_eq!(reviewers[0].place, DefinitionPlace::Shipped);
    let ArmFileContent::Arm(yours) = &reviewers[1].content else {
        panic!("your arm has an error: {:?}", reviewers[1]);
    };
    assert_eq!(yours.tools, [ArmTool::Read, ArmTool::Run]);
}

#[test]
fn a_repos_arms_wait_for_your_trust() {
    let repo = repo_with_readme("# api\n");
    let folder = repo.path().to_path_buf();
    write_arm(
        &folder.join(".tako/arms"),
        "rust-reviewer",
        "replaces: reviewer\n",
    );
    let takod = TestTakod::start_in(TempHome::new(), |_| {});
    let arms = Arms::open(takod, &[repo.path()]);
    let listed = || {
        arms.app
            .list_arm_files(&in_folders(vec![folder.clone()]))
            .unwrap()
    };
    let list = || listed().files;

    assert_eq!(list().len(), DEFAULT_ARMS);
    assert_eq!(listed().not_trusted, std::slice::from_ref(&folder));

    let report = arms.app.get_repo_trust(repo.path()).unwrap();
    assert!(
        report.items[0]
            .lines
            .contains(&"replaces: reviewer".to_string()),
        "{:?}",
        report.items[0].lines
    );
    arms.app
        .set_repo_trust(repo.path(), &report.digest)
        .unwrap();
    assert!(listed().not_trusted.is_empty());
    let files = list();
    let from_the_repo = named(&files, "rust-reviewer");
    assert!(matches!(
        &from_the_repo[0].place,
        DefinitionPlace::Repo { folder: listed, .. } if *listed == folder
    ));

    write_arm(
        &folder.join(".tako/arms"),
        "rust-reviewer",
        "tools: [read, edit]\n",
    );
    arms.next_where(|notification| {
        notification.method == method::REPO_TRUST_CHANGED
            && params::<RepoTrustNotice>(notification).state == TrustState::Changed
    });
    assert_eq!(list().len(), DEFAULT_ARMS);
    assert_eq!(listed().not_trusted, std::slice::from_ref(&folder));
}

#[test]
fn tako_check_reads_arm_files() {
    let repo = repo_with_readme("# api\n");
    write_arm(
        &repo.path().join(".tako/arms"),
        "rust-reviewer",
        "tool: [read]\n",
    );
    let takod = TestTakod::start_in(TempHome::new(), |_| {});
    let app = takod.connect_as(ClientKind::App);
    let found = app.check_files(vec![repo.path().to_path_buf()]).unwrap();
    assert_eq!(found.errors[0].line, Some(3));
    assert_eq!(
        found.errors[0].message,
        "\"tool\" isn't a field of an arm file. Did you mean \"tools\"?"
    );
}
