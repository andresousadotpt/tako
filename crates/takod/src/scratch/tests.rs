use std::os::unix::fs::{PermissionsExt, symlink};

use tako_protocol::agent::PermissionMode;
use tako_protocol::code;

use super::*;

struct Setup {
    root: tempfile::TempDir,
    home: PathBuf,
}

impl Setup {
    fn new() -> Setup {
        let root = tempfile::tempdir().unwrap();
        let home = fs::canonicalize(root.path()).unwrap().join(".tako");
        fs::create_dir(&home).unwrap();
        Setup { root, home }
    }

    fn outside(&self) -> PathBuf {
        let outside = self.root.path().join("outside");
        fs::create_dir_all(&outside).unwrap();
        outside
    }

    fn session_with_its_folder(&self) -> SessionFile {
        let folder = make(&self.home, &session()).unwrap();
        let mut file = SessionFile::new(session(), PermissionMode::AcceptEdits, vec![folder]);
        file.has_scratch_folder = true;
        file
    }
}

#[test]
fn nothing_uses_or_makes_the_scratch_folder_during_a_save() {
    let setup = Setup::new();
    let mut file = setup.session_with_its_folder();
    require(&setup.home, &file).unwrap();
    let folder = folder_of(&setup.home, &session());
    let mark = save_as::Mark::of(&folder).unwrap();
    file.saving = Some(save_as::Saving {
        to: setup.outside().join("btree"),
        was_there: false,
        mark,
    });
    assert_eq!(
        require(&setup.home, &file).unwrap_err().code,
        code::ARM_BUSY
    );

    fs::remove_dir(&folder).unwrap();
    make_again_if_gone(&setup.home, &file).unwrap_err();
    assert!(!folder.exists());
}

fn session() -> SessionId {
    SessionId("session".to_string())
}

#[test]
fn only_you_can_open_a_new_scratch_folder() {
    let setup = Setup::new();
    let folder = make(&setup.home, &session()).unwrap();
    assert_eq!(folder, setup.home.join("scratch/session"));
    for path in [&folder, &setup.home.join(SCRATCH)] {
        let mode = fs::metadata(path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700, "{}", path.display());
    }
}

#[test]
fn never_takes_a_folder_that_is_there() {
    let setup = Setup::new();
    make(&setup.home, &session()).unwrap();
    assert!(make(&setup.home, &session()).is_err());
}

#[test]
fn makes_nothing_behind_a_link() {
    let setup = Setup::new();
    let outside = setup.outside();
    symlink(&outside, setup.home.join(SCRATCH)).unwrap();
    assert!(make(&setup.home, &session()).is_err());
    assert_eq!(fs::read_dir(outside).unwrap().count(), 0);
}

#[test]
fn a_folder_that_is_gone_comes_back_empty() {
    let setup = Setup::new();
    let file = setup.session_with_its_folder();
    fs::remove_dir_all(setup.home.join(SCRATCH)).unwrap();
    make_again_if_gone(&setup.home, &file).unwrap();
    assert!(is_in_place(&setup.home, &file.folders[0]));
}

#[test]
fn a_folder_that_is_there_keeps_its_files() {
    let setup = Setup::new();
    let file = setup.session_with_its_folder();
    let notes = file.folders[0].join("notes.txt");
    fs::write(&notes, "one").unwrap();
    make_again_if_gone(&setup.home, &file).unwrap();
    assert_eq!(fs::read(notes).unwrap(), b"one");
}

#[test]
fn a_link_or_a_file_in_its_place_is_refused() {
    let setup = Setup::new();
    let file = setup.session_with_its_folder();
    let folder = &file.folders[0];
    fs::remove_dir(folder).unwrap();
    symlink(setup.outside(), folder).unwrap();
    let refused = require(&setup.home, &file).unwrap_err();
    assert_eq!(refused.code, code::BAD_FOLDER);
    assert!(is_replaced(&setup.home, folder));
    fs::remove_file(folder).unwrap();
    fs::write(folder, "").unwrap();
    assert!(make_again_if_gone(&setup.home, &file).is_err());
}

#[test]
fn a_session_with_your_folder_gets_no_scratch_folder() {
    let setup = Setup::new();
    let file = SessionFile::new(session(), PermissionMode::Ask, vec![setup.outside()]);
    make_again_if_gone(&setup.home, &file).unwrap();
    assert_eq!(own_folder(&setup.home, &file), None);
    assert!(!setup.home.join(SCRATCH).exists());
}

#[test]
fn holds_every_path_in_it_also_through_a_link() {
    let setup = Setup::new();
    let folder = make(&setup.home, &session()).unwrap();
    let link = setup.root.path().join("link");
    symlink(&folder, &link).unwrap();
    for inside in [&folder, &folder.join("src"), &link] {
        assert!(holds(&setup.home, inside), "{}", inside.display());
    }
    assert!(!holds(&setup.home, &setup.outside()));
    assert!(!holds(&setup.home, &setup.home.join("sessions")));
}
