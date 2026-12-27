use std::fs;
use std::path::{Path, PathBuf};

use tako_integration::arms::{Arms, rpc_error};
use tako_integration::git::repo_with_readme;
use tako_integration::{TestTakod, next_notification_named};
use tako_protocol::arm_file::{ArmFile, ArmFileListParams};
use tako_protocol::definition::{
    CopyOf, DefinitionCreateParams, DefinitionKind, DefinitionPlace, NewDefinitionPlace,
};
use tako_protocol::loop_file::LoopFileContent;
use tako_protocol::trust::TrustState;
use tako_protocol::{code, method};
use tako_testkit::TempHome;

fn new_arm(name: &str, place: NewDefinitionPlace) -> DefinitionCreateParams {
    DefinitionCreateParams {
        kind: DefinitionKind::Arm,
        name: name.to_string(),
        place,
        copy_of: None,
    }
}

fn copy(
    kind: DefinitionKind,
    of: &str,
    from: DefinitionPlace,
    name: &str,
) -> DefinitionCreateParams {
    DefinitionCreateParams {
        kind,
        name: name.to_string(),
        place: NewDefinitionPlace::You,
        copy_of: Some(CopyOf {
            name: of.to_string(),
            place: from,
        }),
    }
}

fn in_repo(folder: &Path) -> NewDefinitionPlace {
    NewDefinitionPlace::Repo {
        folder: folder.to_path_buf(),
    }
}

fn arms_in(arms: &Arms, folder: &Path) -> Vec<ArmFile> {
    let params = ArmFileListParams {
        folders: vec![folder.to_path_buf()],
        session: None,
    };
    arms.app.list_arm_files(&params).unwrap().files
}

fn refused(arms: &Arms, params: &DefinitionCreateParams) -> i32 {
    rpc_error(arms.app.create_definition(params)).code
}

fn open(repo: &Path) -> Arms {
    Arms::open(TestTakod::start_in(TempHome::new(), |_| {}), &[repo])
}

#[test]
fn a_new_arm_in_a_repo_runs_with_no_trust_question() {
    let repo = repo_with_readme("# api\n");
    let arms = open(repo.path());
    let params = new_arm("rollback-check", in_repo(repo.path()));
    let created = arms.app.create_definition(&params).unwrap();
    assert_eq!(
        created.path,
        repo.path().join(".tako/arms/rollback-check.md")
    );
    next_notification_named(&arms.app, method::ARM_FILE_CHANGED);

    let listed = arms_in(&arms, repo.path());
    assert!(listed.iter().any(|arm| arm.name == "rollback-check"));
    let trust = arms.app.get_repo_trust(repo.path()).unwrap();
    assert_eq!(trust.state, TrustState::Trusted);
    assert_eq!(refused(&arms, &params), code::NAME_TAKEN);
}

#[test]
fn a_repo_you_dont_trust_gets_no_new_arm() {
    let repo = repo_with_readme("# api\n");
    let theirs = repo.path().join(".tako/arms");
    fs::create_dir_all(&theirs).unwrap();
    fs::write(
        theirs.join("theirs.md"),
        "---\nname: theirs\n---\nCheck it.\n",
    )
    .unwrap();
    let arms = open(repo.path());
    assert_eq!(
        refused(&arms, &new_arm("mine", in_repo(repo.path()))),
        code::NOT_TRUSTED
    );
    assert!(!theirs.join("mine.md").exists());
}

#[test]
fn a_link_out_of_the_repo_gets_no_new_arm() {
    let repo = repo_with_readme("# api\n");
    let elsewhere = tempfile::tempdir().unwrap();
    let arms = open(repo.path());
    fs::create_dir(repo.path().join(".tako")).unwrap();
    std::os::unix::fs::symlink(elsewhere.path(), repo.path().join(".tako/arms")).unwrap();
    assert_eq!(
        refused(&arms, &new_arm("mine", in_repo(repo.path()))),
        code::INVALID_PARAMS
    );
    assert_eq!(fs::read_dir(elsewhere.path()).unwrap().count(), 0);
}

#[test]
fn you_edit_a_default_arm_in_your_own_copy() {
    let repo = repo_with_readme("# api\n");
    let arms = open(repo.path());
    let own = copy(
        DefinitionKind::Arm,
        "reviewer",
        DefinitionPlace::Shipped,
        "reviewer",
    );
    let created = arms.app.create_definition(&own).unwrap();
    let text = fs::read_to_string(created.path).unwrap();
    assert!(text.contains("shown_name: Reviewer"), "{text}");
}

#[test]
fn a_copy_of_a_loop_has_its_stages_and_its_own_name() {
    let repo = repo_with_readme("# api\n");
    let arms = open(repo.path());
    let careful = copy(
        DefinitionKind::Loop,
        "feature",
        DefinitionPlace::Shipped,
        "careful",
    );
    let path = arms.app.create_definition(&careful).unwrap().path;
    let loops = arms.app.list_loops(Vec::new()).unwrap().files;
    let read = |name: &str| {
        let found = loops.iter().find(|file| file.name == name).unwrap();
        match &found.content {
            LoopFileContent::Loop(fields) => fields.clone(),
            LoopFileContent::Error(error) => panic!("{error:?}"),
        }
    };
    assert_eq!(read("careful").entries, read("feature").entries);
    assert_eq!(read("careful").intent, None);

    let again = copy(
        DefinitionKind::Loop,
        "careful",
        DefinitionPlace::Yours { path },
        "more-careful",
    );
    arms.app.create_definition(&again).unwrap();
}

#[test]
fn a_new_file_needs_a_good_name_a_real_folder_and_a_known_original() {
    let repo = repo_with_readme("# api\n");
    let arms = open(repo.path());
    assert_eq!(
        refused(&arms, &new_arm("../escape", NewDefinitionPlace::You)),
        code::INVALID_PARAMS
    );
    let gone = NewDefinitionPlace::Repo {
        folder: PathBuf::from("/nowhere/at/all"),
    };
    assert_eq!(refused(&arms, &new_arm("mine", gone)), code::BAD_FOLDER);
    let private = DefinitionPlace::Yours {
        path: repo.path().join("README.md"),
    };
    assert_eq!(
        refused(&arms, &copy(DefinitionKind::Arm, "README", private, "mine")),
        code::NOT_FOUND
    );
    let no_original = DefinitionCreateParams {
        kind: DefinitionKind::Loop,
        ..new_arm("mine", NewDefinitionPlace::You)
    };
    assert_eq!(refused(&arms, &no_original), code::INVALID_PARAMS);
}
