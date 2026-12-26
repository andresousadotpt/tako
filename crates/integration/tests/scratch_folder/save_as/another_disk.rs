use std::process::Command;

use super::*;

struct Disk {
    folder: tempfile::TempDir,
}

impl Disk {
    fn new(kind: &str) -> Disk {
        let folder = tempfile::tempdir().unwrap();
        let disk = Disk { folder };
        fs::create_dir(disk.path()).unwrap();
        let image = disk.folder.path().join("disk.dmg");
        hdiutil(
            &[
                "create", "-quiet", "-size", "8m", "-fs", kind, "-volname", "Sample",
            ],
            &image,
        );
        let place = disk.path();
        hdiutil(
            &[
                "attach",
                "-quiet",
                "-nobrowse",
                "-noautoopen",
                "-mountpoint",
                place.to_str().unwrap(),
            ],
            &image,
        );
        disk
    }

    fn path(&self) -> PathBuf {
        self.folder.path().join("disk")
    }
}

impl Drop for Disk {
    fn drop(&mut self) {
        let _ = Command::new("/usr/bin/hdiutil")
            .args(["detach", "-quiet", "-force"])
            .arg(self.path())
            .status();
    }
}

fn hdiutil(args: &[&str], image: &Path) {
    let done = Command::new("/usr/bin/hdiutil")
        .args(args)
        .arg(image)
        .status();
    assert!(done.unwrap().success(), "hdiutil {args:?}");
}

#[test]
fn the_files_are_copied_to_another_disk() {
    let disk = Disk::new("HFS+");
    let saving = Saving::new(&format!("{WRITES}{TURN}"));
    let arm = start_and_end_the_turn(&saving.arms);
    let script = saving.scratch.join("run.sh");
    fs::write(&script, "#!/bin/sh\n").unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    symlink("run.sh", saving.scratch.join("link")).unwrap();
    let to = disk.path().join("btree");
    save(&saving.arms.app, &saving.arms.session, &to).unwrap();
    saving.is_in(&to);
    assert_eq!(fs::read(to.join("notes.txt")).unwrap(), b"one");
    assert_eq!(fs::read_link(to.join("link")).unwrap(), Path::new("run.sh"));
    let mode = fs::metadata(to.join("run.sh")).unwrap().permissions();
    assert_eq!(mode.mode() & 0o777, 0o755);
    assert!(!saving.scratch.exists());
    saving.arms.app.prompt_arm(&arm, "Go on").unwrap();
    turn_ends(&saving.arms, &arm);
}

#[test]
fn a_full_disk_leaves_all_as_it_was() {
    let disk = Disk::new("HFS+");
    let saving = Saving::new(WRITES);
    start_and_end_the_turn(&saving.arms);
    let large: Vec<u8> = (0..12_000_000_u32).map(|n| n.to_le_bytes()[0]).collect();
    fs::write(saving.scratch.join("large.bin"), &large).unwrap();
    let to = disk.path().join("btree");
    let error = rpc_error(save(&saving.arms.app, &saving.arms.session, &to));
    assert_eq!(
        error.message,
        "tako couldn't save the scratch folder: large.bin: No space left on device"
    );
    assert!(!to.exists());
    saving.is_not_moved();
    assert!(fs::read(saving.scratch.join("large.bin")).unwrap() == large);
    assert_eq!(fs::read(saving.scratch.join("notes.txt")).unwrap(), b"one");
}

#[test]
fn a_disk_that_keeps_no_permissions_is_refused() {
    let disk = Disk::new("MS-DOS");
    let saving = Saving::new(WRITES);
    start_and_end_the_turn(&saving.arms);
    let to = disk.path().join("btree");
    save(&saving.arms.app, &saving.arms.session, &to).unwrap_err();
    assert!(!to.exists());
    saving.is_not_moved();
    assert_eq!(fs::read(saving.scratch.join("notes.txt")).unwrap(), b"one");
}
