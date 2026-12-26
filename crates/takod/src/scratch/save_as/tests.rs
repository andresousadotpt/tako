use std::collections::BTreeMap;
use std::io::Write;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use super::*;
use crate::scratch;

const BOTH_WAYS: [Way; 2] = [Way::Rename, Way::Copy];

struct Setup {
    root: tempfile::TempDir,
    home: PathBuf,
    scratch: PathBuf,
    to: PathBuf,
}

fn session() -> SessionId {
    SessionId("session".to_string())
}

fn odd_name() -> OsString {
    OsString::from_vec("nœud \n\"a\" -f.txt".as_bytes().to_vec())
}

impl Setup {
    fn new() -> Setup {
        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("home");
        fs::create_dir(&home).unwrap();
        fs::create_dir(root.path().join("code")).unwrap();
        let scratch = scratch::make(&home, &session()).unwrap();
        fs::write(scratch.join("notes.txt"), "notes").unwrap();
        fs::write(scratch.join(odd_name()), "odd").unwrap();
        fs::create_dir_all(scratch.join("src/empty")).unwrap();
        fs::write(scratch.join("src/run.sh"), "#!/bin/sh\n").unwrap();
        set_mode(&scratch.join("src/run.sh"), 0o755);
        set_mode(&scratch.join("src/empty"), 0o500);
        symlink("notes.txt", scratch.join("link")).unwrap();
        symlink("/nowhere/at/all", scratch.join("dangling")).unwrap();
        symlink("src", scratch.join("folder-link")).unwrap();
        Setup {
            to: root.path().join("code/btree"),
            home,
            scratch,
            root,
        }
    }

    fn plan(&self) -> Result<Move, CantSaveAs> {
        Move::plan(&self.home, &session(), &self.to)
    }

    fn refuses(&self, to: &Path) -> WhyNotThere {
        match Move::plan(&self.home, &session(), to) {
            Err(CantSaveAs::NotThere(why)) => why,
            Err(other) => panic!("{other:?}"),
            Ok(_) => panic!("{} is fine", to.display()),
        }
    }
}

fn set_mode(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

fn everything_in(folder: &Path) -> BTreeMap<PathBuf, (u32, Vec<u8>)> {
    let mut found = BTreeMap::new();
    let mut to_read = vec![folder.to_path_buf()];
    while let Some(inside) = to_read.pop() {
        for entry in fs::read_dir(&inside).unwrap() {
            let path = entry.unwrap().path();
            let metadata = fs::symlink_metadata(&path).unwrap();
            let mode = metadata.permissions().mode() & 0o7777;
            let name = path.strip_prefix(folder).unwrap().to_path_buf();
            let (mode, bytes) = if metadata.is_symlink() {
                (0, fs::read_link(&path).unwrap().into_os_string().into_vec())
            } else if metadata.is_dir() {
                to_read.push(path);
                (mode, b"folder".to_vec())
            } else {
                (mode, fs::read(&path).unwrap())
            };
            found.insert(name, (mode, bytes));
        }
    }
    found
}

#[test]
fn every_file_goes_there_as_it_was() {
    for way in BOTH_WAYS {
        for is_there in [false, true] {
            let setup = Setup::new();
            if is_there {
                fs::create_dir(&setup.to).unwrap();
            }
            let before = everything_in(&setup.scratch);
            assert_eq!(before.len(), 8);
            let planned = setup.plan().unwrap();
            assert_eq!(planned.saving().was_there, is_there);
            assert_eq!(planned.run(way).unwrap(), way);
            assert_eq!(everything_in(&setup.to), before);
            delete_the_old_one(&setup.home, &session(), &setup.to).unwrap();
            assert!(is_gone(&setup.scratch));
            assert_eq!(everything_in(&setup.to), before);
        }
    }
}

#[test]
fn the_times_of_files_and_folders_stay_in_a_copy() {
    let setup = Setup::new();
    let time_of = |folder: &Path, name: &str| {
        let found = fs::metadata(folder.join(name)).unwrap();
        found.modified().unwrap()
    };
    let before = ["notes.txt", "src"].map(|name| time_of(&setup.scratch, name));
    setup.plan().unwrap().run(Way::Copy).unwrap();
    let after = ["notes.txt", "src"].map(|name| time_of(&setup.to, name));
    assert_eq!(after, before);
}

#[test]
fn a_place_that_isnt_a_new_or_empty_folder_is_refused() {
    let setup = Setup::new();
    let code = setup.root.path().join("code");
    fs::create_dir(code.join("full")).unwrap();
    fs::write(code.join("full/.DS_Store"), "").unwrap();
    fs::write(code.join("file"), "yours").unwrap();
    fs::create_dir(code.join("empty")).unwrap();
    symlink(code.join("empty"), code.join("link")).unwrap();
    symlink(&setup.home, code.join("home-link")).unwrap();
    let up = setup.root.path().join("code/../code/btree");
    assert_eq!(setup.refuses(&code.join("full")), WhyNotThere::NotEmpty);
    for no_folder in [
        code.join("file"),
        code.join("link"),
        up,
        PathBuf::from("btree"),
        PathBuf::from("/"),
    ] {
        assert_eq!(setup.refuses(&no_folder), WhyNotThere::NotAFolder);
    }
    for in_tako in [
        setup.home.join("btree"),
        setup.scratch.join("btree"),
        code.join("home-link/btree"),
    ] {
        assert_eq!(setup.refuses(&in_tako), WhyNotThere::HoldsTako);
    }
}

#[test]
fn a_file_that_appears_after_the_check_stays() {
    for way in BOTH_WAYS {
        for is_there in [false, true] {
            let setup = Setup::new();
            if is_there {
                fs::create_dir(&setup.to).unwrap();
            }
            let before = everything_in(&setup.scratch);
            let planned = setup.plan().unwrap();
            fs::create_dir_all(&setup.to).unwrap();
            fs::write(setup.to.join("notes.txt"), "yours").unwrap();
            let refused = planned.run(way).unwrap_err();
            assert!(
                matches!(refused, CantSaveAs::NotThere(WhyNotThere::NotEmpty)),
                "{refused:?}"
            );
            assert_eq!(everything_in(&setup.scratch), before);
            let yours = fs::read(setup.to.join("notes.txt")).unwrap();
            assert_eq!(yours, b"yours");
        }
    }
}

#[test]
fn nothing_goes_through_a_link_that_took_the_place_of_the_new_folder() {
    for way in BOTH_WAYS {
        for is_there in [false, true] {
            let setup = Setup::new();
            let outside = setup.root.path().join("outside");
            fs::create_dir(&outside).unwrap();
            if is_there {
                fs::create_dir(&setup.to).unwrap();
            }
            let before = everything_in(&setup.scratch);
            let planned = setup.plan().unwrap();
            let _ = fs::remove_dir(&setup.to);
            symlink(&outside, &setup.to).unwrap();
            planned.run(way).unwrap_err();
            assert!(copy::names_nothing(&outside).unwrap());
            assert_eq!(everything_in(&setup.scratch), before);
        }
    }
}

#[test]
fn a_link_that_took_the_place_of_the_scratch_folder_stays() {
    for way in BOTH_WAYS {
        let setup = Setup::new();
        let outside = setup.root.path().join("outside");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("yours.txt"), "yours").unwrap();
        let planned = setup.plan().unwrap();
        fs::rename(&setup.scratch, setup.root.path().join("aside")).unwrap();
        symlink(&outside, &setup.scratch).unwrap();
        planned.run(way).unwrap_err();
        assert!(is_gone(&setup.to));
        assert_eq!(fs::read_link(&setup.scratch).unwrap(), outside);
        assert!(outside.join("yours.txt").exists());
        assert!(setup.plan().is_err());
    }
}

#[test]
fn a_file_that_cant_be_read_moves_but_doesnt_copy() {
    let setup = Setup::new();
    let closed = setup.scratch.join("src/closed.txt");
    fs::write(&closed, "closed").unwrap();
    set_mode(&closed, 0o000);
    let refused = setup.plan().unwrap().run(Way::Copy).unwrap_err();
    let CantSaveAs::Files(error) = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(error.to_string(), "src/closed.txt: Permission denied");
    assert!(is_gone(&setup.to));
    setup.plan().unwrap().run(Way::Rename).unwrap();
    let moved = setup.to.join("src/closed.txt");
    set_mode(&moved, 0o600);
    assert_eq!(fs::read(moved).unwrap(), b"closed");
}

#[test]
fn a_socket_is_never_left_behind_without_a_word() {
    let setup = Setup::new();
    let _socket = std::os::unix::net::UnixListener::bind(setup.scratch.join("s")).unwrap();
    let refused = setup.plan().unwrap().run(Way::Copy).unwrap_err();
    let CantSaveAs::Files(error) = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(error.to_string(), "s: it isn't a file, a folder, or a link");
    assert!(is_gone(&setup.to));
}

#[test]
fn an_undo_puts_every_file_back() {
    for way in BOTH_WAYS {
        for is_there in [false, true] {
            let setup = Setup::new();
            if is_there {
                fs::create_dir(&setup.to).unwrap();
            }
            let before = everything_in(&setup.scratch);
            let planned = setup.plan().unwrap();
            planned.run(way).unwrap();
            planned.undo(way).unwrap();
            assert_eq!(everything_in(&setup.scratch), before);
            assert_eq!(!is_gone(&setup.to), is_there);
            assert!(is_gone(&setup.to) || copy::names_nothing(&setup.to).unwrap());
        }
    }
}

#[test]
fn a_stop_after_the_move_goes_on_and_one_before_it_goes_back() {
    let setup = Setup::new();
    let planned = setup.plan().unwrap();
    assert_eq!(left_off(planned.saving()), LeftOff::BeforeTheMove);
    planned.run(Way::Rename).unwrap();
    assert_eq!(left_off(planned.saving()), LeftOff::AfterTheMove);
    let setup = Setup::new();
    let planned = setup.plan().unwrap();
    planned.run(Way::Copy).unwrap();
    assert_eq!(left_off(planned.saving()), LeftOff::BeforeTheMove);
}

#[test]
fn a_stop_in_the_middle_of_a_copy_leaves_only_your_files_there() {
    for is_there in [false, true] {
        let setup = Setup::new();
        if is_there {
            fs::create_dir(&setup.to).unwrap();
        }
        let before = everything_in(&setup.scratch);
        let planned = setup.plan().unwrap();
        planned.run(Way::Copy).unwrap();
        fs::write(setup.to.join("notes.txt"), "no").unwrap();
        fs::write(setup.to.join("src/run.sh"), "yours, and longer").unwrap();
        undo_what_is_left(&setup.home, &session(), planned.saving());
        assert_eq!(everything_in(&setup.scratch), before);
        let kept = everything_in(&setup.to);
        let names: Vec<_> = kept.keys().map(|path| path.to_str().unwrap()).collect();
        assert_eq!(names, ["src", "src/run.sh"]);
    }
}

#[test]
fn an_empty_folder_of_yours_comes_back_after_a_stop() {
    let setup = Setup::new();
    fs::create_dir(&setup.to).unwrap();
    let planned = setup.plan().unwrap();
    fs::remove_dir(&setup.to).unwrap();
    undo_what_is_left(&setup.home, &session(), planned.saving());
    assert!(copy::names_nothing(&setup.to).unwrap());
}

#[test]
fn when_tako_cant_tell_both_copies_stay() {
    let setup = Setup::new();
    let planned = setup.plan().unwrap();
    planned.run(Way::Copy).unwrap();
    let copied = everything_in(&setup.to);
    fs::rename(&setup.scratch, setup.root.path().join("aside")).unwrap();
    undo_what_is_left(&setup.home, &session(), planned.saving());
    assert_eq!(everything_in(&setup.to), copied);
}

#[test]
fn a_file_that_changed_after_the_copy_stays_in_the_scratch_folder() {
    let setup = Setup::new();
    setup.plan().unwrap().run(Way::Copy).unwrap();
    fs::write(setup.scratch.join("notes.txt"), "newer").unwrap();
    fs::write(setup.scratch.join("late.txt"), "late").unwrap();
    delete_the_old_one(&setup.home, &session(), &setup.to).unwrap_err();
    let left = everything_in(&setup.scratch);
    let names: Vec<_> = left.keys().map(|path| path.to_str().unwrap()).collect();
    assert_eq!(names, ["late.txt", "notes.txt"]);
    assert_eq!(fs::read(setup.to.join("notes.txt")).unwrap(), b"notes");
}

#[test]
fn a_file_that_grows_during_a_copy_stops_the_save() {
    let setup = Setup::new();
    let growing = setup.scratch.join("log.txt");
    fs::write(&growing, "first\n").unwrap();
    let stop = AtomicBool::new(false);
    thread::scope(|scope| {
        scope.spawn(|| {
            let mut log = fs::OpenOptions::new().append(true).open(&growing).unwrap();
            while !stop.load(Ordering::Relaxed) {
                log.write_all(b"more\n").unwrap();
            }
        });
        let ran = setup.plan().unwrap().run(Way::Copy);
        stop.store(true, Ordering::Relaxed);
        assert!(matches!(ran, Err(CantSaveAs::Changed)), "{ran:?}");
    });
    assert!(growing.exists());
    assert!(is_gone(&setup.to));
}

#[test]
fn nothing_goes_while_the_new_folder_cant_be_read() {
    let setup = Setup::new();
    let before = everything_in(&setup.scratch);
    setup.plan().unwrap().run(Way::Copy).unwrap();
    fs::rename(&setup.to, setup.root.path().join("unplugged")).unwrap();
    delete_the_old_one(&setup.home, &session(), &setup.to).unwrap_err();
    assert_eq!(everything_in(&setup.scratch), before);
}
