use std::os::unix::fs::{PermissionsExt, symlink};
use std::process::Command;

use tempfile::TempDir;

use super::*;

struct Repo {
    _root: TempDir,
    root: PathBuf,
    folder: PathBuf,
    folders: SessionFolders,
}

impl Repo {
    fn new() -> Repo {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().canonicalize().unwrap();
        let folder = root.join("repo");
        fs::create_dir(&folder).unwrap();
        Repo {
            folders: SessionFolders::with(&[(&folder, true)]),
            _root: temporary,
            root,
            folder,
        }
    }

    fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.folder.join(name);
        fs::write(&path, bytes).unwrap();
        path
    }

    fn open(&self, path: &Path) -> (DiskFile, String) {
        open(path, &self.folders).unwrap()
    }

    fn reason(&self, path: &Path) -> WhyNot {
        open(path, &self.folders).unwrap_err().reason
    }

    fn save(&self, file: &DiskFile, text: &str) -> Result<DiskFile, CantSave> {
        save(file, text, &self.folders)
    }

    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(&self.folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o7777
}

fn set_mode(path: &Path, mode: u32) {
    fs::set_permissions(path, PermissionsExt::from_mode(mode)).unwrap();
}

#[test]
fn a_save_writes_the_text_and_leaves_no_other_file() {
    let repo = Repo::new();
    let path = repo.write("net.ts", b"old\n");
    let (file, text) = repo.open(&path);
    assert_eq!(text, "old\n");
    assert_eq!(file.place.as_ref().unwrap().path, Path::new("net.ts"));
    let saved = repo.save(&file, "new\n").unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"new\n");
    assert_eq!(repo.names(), ["net.ts"]);
    repo.save(&saved, "newer\n").unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"newer\n");
}

#[test]
fn windows_line_ends_and_a_byte_order_mark_come_back() {
    let repo = Repo::new();
    let path = repo.write("a.txt", b"\xEF\xBB\xBFone\r\ntwo");
    let (file, text) = repo.open(&path);
    assert_eq!(text, "one\ntwo");
    repo.save(&file, "one\nnew\ntwo").unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"\xEF\xBB\xBFone\r\nnew\r\ntwo");
}

#[test]
fn a_save_keeps_the_mode_and_the_extended_attributes() {
    let repo = Repo::new();
    let path = repo.write("run.sh", b"old\n");
    set_mode(&path, 0o751);
    let tagged = Command::new("/usr/bin/xattr")
        .args(["-w", "tako.test", "kept"])
        .arg(&path)
        .status()
        .unwrap();
    assert!(tagged.success());
    let (file, _) = repo.open(&path);
    repo.save(&file, "new\n").unwrap();
    assert_eq!(mode(&path), 0o751);
    let attribute = Command::new("/usr/bin/xattr")
        .args(["-p", "tako.test"])
        .arg(&path)
        .output()
        .unwrap();
    assert_eq!(attribute.stdout, b"kept\n");
}

#[test]
fn a_link_inside_the_folders_saves_the_file_it_points_to() {
    let repo = Repo::new();
    let real = repo.write("real.ts", b"old\n");
    let link = repo.folder.join("link.ts");
    symlink("real.ts", &link).unwrap();
    let (file, _) = repo.open(&link);
    assert_eq!(file.path, real);
    repo.save(&file, "new\n").unwrap();
    assert!(link.is_symlink());
    assert_eq!(fs::read(&real).unwrap(), b"new\n");
}

#[test]
fn a_link_that_leaves_the_folders_opens_but_never_saves() {
    let repo = Repo::new();
    let secret = repo.root.join("secret");
    fs::write(&secret, "old\n").unwrap();
    let link = repo.folder.join("link.ts");
    symlink(&secret, &link).unwrap();
    let (file, _) = repo.open(&link);
    assert_eq!(file.place, None);
    assert_eq!(repo.save(&file, "new\n"), Err(CantSave::OutsideTheSession));
    assert_eq!(fs::read(&secret).unwrap(), b"old\n");
}

#[test]
fn a_file_that_became_a_link_after_you_opened_it_is_not_followed() {
    let repo = Repo::new();
    let secret = repo.root.join("secret");
    fs::write(&secret, "old\n").unwrap();
    let path = repo.write("net.ts", b"old\n");
    let other = repo.write("other.ts", b"old\n");
    let (file, _) = repo.open(&path);
    fs::remove_file(&path).unwrap();
    symlink(&secret, &path).unwrap();
    assert_eq!(repo.save(&file, "new\n"), Err(CantSave::OutsideTheSession));
    fs::remove_file(&path).unwrap();
    symlink(&other, &path).unwrap();
    assert_eq!(repo.save(&file, "new\n"), Err(CantSave::ChangedOnDisk));
    assert_eq!(fs::read(&secret).unwrap(), b"old\n");
    assert_eq!(fs::read(&other).unwrap(), b"old\n");
}

#[test]
fn a_folder_that_became_a_link_is_not_followed() {
    let repo = Repo::new();
    let outside = repo.root.join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("net.ts"), "old\n").unwrap();
    fs::create_dir(repo.folder.join("lib")).unwrap();
    let path = repo.write("lib/net.ts", b"old\n");
    let (file, _) = repo.open(&path);
    fs::rename(repo.folder.join("lib"), repo.folder.join("lib-old")).unwrap();
    symlink(&outside, repo.folder.join("lib")).unwrap();
    assert_eq!(repo.save(&file, "new\n"), Err(CantSave::OutsideTheSession));
    assert_eq!(fs::read(outside.join("net.ts")).unwrap(), b"old\n");
}

#[test]
fn a_hard_link_stays_one_file() {
    let repo = Repo::new();
    let path = repo.write("a.txt", b"old and long\n");
    let other = repo.folder.join("b.txt");
    fs::hard_link(&path, &other).unwrap();
    let (file, _) = repo.open(&path);
    repo.save(&file, "new\n").unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"new\n");
    assert_eq!(fs::read(&other).unwrap(), b"new\n");
    assert_eq!(repo.names(), ["a.txt", "b.txt"]);
}

#[test]
fn a_change_on_disk_stops_the_save() {
    let repo = Repo::new();
    let path = repo.write("net.ts", b"old\n");
    let (file, _) = repo.open(&path);
    fs::write(&path, "from the Writer\n").unwrap();
    assert_eq!(repo.save(&file, "mine\n"), Err(CantSave::ChangedOnDisk));
    assert_eq!(fs::read(&path).unwrap(), b"from the Writer\n");
    assert_eq!(repo.names(), ["net.ts"]);
}

#[test]
fn a_change_on_disk_to_the_same_text_counts_as_saved() {
    let repo = Repo::new();
    let path = repo.write("net.ts", b"old\n");
    let (file, _) = repo.open(&path);
    fs::write(&path, "same\n").unwrap();
    let saved = repo.save(&file, "same\n").unwrap();
    repo.save(&saved, "next\n").unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"next\n");
}

#[test]
fn a_deleted_file_is_not_made_again() {
    let repo = Repo::new();
    let path = repo.write("net.ts", b"old\n");
    let (file, _) = repo.open(&path);
    fs::remove_file(&path).unwrap();
    assert_eq!(repo.save(&file, "new\n"), Err(CantSave::DeletedOnDisk));
    assert!(!path.exists());
}

#[test]
fn a_read_only_file_or_folder_keeps_the_old_file() {
    let repo = Repo::new();
    let path = repo.write("net.ts", b"old\n");
    let (file, _) = repo.open(&path);
    set_mode(&path, 0o444);
    assert_eq!(repo.save(&file, "new\n"), Err(CantSave::PermissionDenied));
    set_mode(&path, 0o644);
    set_mode(&repo.folder, 0o555);
    let refused = repo.save(&file, "new\n");
    set_mode(&repo.folder, 0o755);
    assert_eq!(refused, Err(CantSave::PermissionDenied));
    assert_eq!(fs::read(&path).unwrap(), b"old\n");
    assert_eq!(repo.names(), ["net.ts"]);
}

#[test]
fn a_locked_file_is_not_a_folder_that_macos_blocks() {
    let repo = Repo::new();
    let path = repo.write("net.ts", b"old\n");
    let (file, _) = repo.open(&path);
    let set_flag = |flag: &str| {
        let status = Command::new("/usr/bin/chflags")
            .arg(flag)
            .arg(&path)
            .status();
        assert!(status.unwrap().success());
    };
    set_flag("uchg");
    let refused = repo.save(&file, "new\n");
    set_flag("nouchg");
    assert_eq!(refused, Err(CantSave::PermissionDenied));
    assert_eq!(fs::read(&path).unwrap(), b"old\n");
}

#[test]
fn a_file_that_is_not_text_says_why() {
    let repo = Repo::new();
    let binary = repo.write("icon.png", &[0x89, b'P', b'N', b'G', 0]);
    let latin = repo.write("old.txt", &[b'a', 0xE9]);
    let big = repo.write("big.txt", b"");
    let sparse = File::options().write(true).open(&big).unwrap();
    sparse.set_len(BIGGEST_FILE + 1).unwrap();
    assert_eq!(repo.reason(&binary), WhyNot::Binary);
    assert_eq!(repo.reason(&latin), WhyNot::OtherEncoding);
    assert_eq!(repo.reason(&big), WhyNot::TooBig);
    assert_eq!(repo.reason(&repo.folder), WhyNot::Folder);
    assert_eq!(repo.reason(&repo.folder.join("gone")), WhyNot::NotThere);
    assert_eq!(repo.reason(&binary.join("gone")), WhyNot::NotThere);
}

#[test]
fn a_file_you_cant_read_says_why() {
    let repo = Repo::new();
    let path = repo.write("local.json", b"{}");
    fs::set_permissions(&path, PermissionsExt::from_mode(0o000)).unwrap();
    assert_eq!(repo.reason(&path), WhyNot::PermissionDenied);
    let blocked = io::Error::from_raw_os_error(libc::EPERM);
    assert_eq!(why_not(&blocked), WhyNot::BlockedByMacOs);
    let broken = io::Error::from_raw_os_error(libc::EIO);
    assert_eq!(
        why_not(&broken),
        WhyNot::Failed("input/output error".to_string())
    );
}

#[test]
fn a_missing_file_keeps_its_place() {
    let repo = Repo::new();
    let gone = repo.folder.join("lib/gone.ts");
    let cant_open = open(&gone, &repo.folders).unwrap_err();
    assert_eq!(cant_open.place.unwrap().path, Path::new("lib/gone.ts"));
}

#[test]
fn a_pipe_does_not_make_the_app_wait() {
    let repo = Repo::new();
    let pipe = repo.folder.join("pipe");
    let made = Command::new("/usr/bin/mkfifo").arg(&pipe).status().unwrap();
    assert!(made.success());
    assert_eq!(repo.reason(&pipe), WhyNot::NotAFile);
}

#[test]
fn an_error_has_no_code_and_no_capital() {
    let error = io::Error::from_raw_os_error(libc::ENOSPC);
    assert_eq!(shown_error(&error), "no space left on device");
}

fn old_file(path: &Path) -> (Folder, &OsStr, OldFile) {
    let (folder, name) = folder_and_name(path).unwrap();
    let mut file = folder.open_file(name, Access::ReadAndWrite).unwrap();
    let old = OldFile {
        before: file.metadata().unwrap(),
        bytes: read_all(&mut file).unwrap(),
        file,
    };
    (folder, name, old)
}

#[test]
fn a_change_while_a_save_runs_stops_the_save() {
    let repo = Repo::new();
    let path = repo.write("net.ts", b"old\n");
    let (folder, name, old) = old_file(&path);
    fs::write(&path, "new\n").unwrap();
    let written = write(&folder, name, old, b"mine\n");
    assert_eq!(written, Err(CantSave::ChangedOnDisk));
    assert_eq!(fs::read(&path).unwrap(), b"new\n");
    assert_eq!(repo.names(), ["net.ts"]);
}

#[test]
fn a_file_put_in_its_place_while_a_save_runs_stays() {
    let repo = Repo::new();
    let path = repo.write("net.ts", b"old\n");
    let (folder, name, old) = old_file(&path);
    let other = repo.write("other.ts", b"from the Writer\n");
    fs::rename(&other, &path).unwrap();
    let written = write(&folder, name, old, b"mine\n");
    assert_eq!(written, Err(CantSave::ChangedOnDisk));
    assert_eq!(fs::read(&path).unwrap(), b"from the Writer\n");
}

#[test]
fn a_hard_link_that_changes_while_a_save_runs_stops_the_save() {
    let repo = Repo::new();
    let path = repo.write("a.txt", b"old\n");
    fs::hard_link(&path, repo.folder.join("b.txt")).unwrap();
    let (folder, name, old) = old_file(&path);
    fs::write(&path, "new\n").unwrap();
    let written = write(&folder, name, old, b"mine\n");
    assert_eq!(written, Err(CantSave::ChangedOnDisk));
    assert_eq!(fs::read(&path).unwrap(), b"new\n");
    assert_eq!(repo.names(), ["a.txt", "b.txt"]);
}

#[test]
fn keeping_your_text_writes_over_the_version_you_saw_only() {
    let repo = Repo::new();
    let path = repo.write("net.ts", b"old\r\n");
    let (file, _) = repo.open(&path);
    fs::write(&path, "from the Writer\n").unwrap();
    let (theirs, _) = repo.open(&path);
    fs::write(&path, "from the Writer, again\n").unwrap();
    let over = file.over(&theirs);
    assert_eq!(repo.save(&over, "mine\n"), Err(CantSave::ChangedOnDisk));
    fs::write(&path, "from the Writer\n").unwrap();
    repo.save(&over, "mine\n").unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"mine\r\n");
}

#[test]
fn a_deleted_file_comes_back_with_its_folder_and_its_mode() {
    let repo = Repo::new();
    fs::create_dir_all(repo.folder.join("src/lib")).unwrap();
    let path = repo.write("src/lib/run.sh", b"old\n");
    set_mode(&path, 0o751);
    let (file, _) = repo.open(&path);
    fs::remove_dir_all(repo.folder.join("src")).unwrap();
    let saved = save_again(&file, "mine\n", &repo.folders).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"mine\n");
    assert_eq!(mode(&path), 0o751);
    repo.save(&saved, "next\n").unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"next\n");
}

#[test]
fn a_new_file_with_the_same_name_is_not_overwritten() {
    let repo = Repo::new();
    let path = repo.write("net.ts", b"old\n");
    let (file, _) = repo.open(&path);
    fs::remove_file(&path).unwrap();
    fs::write(&path, "from the Writer\n").unwrap();
    let saved = save_again(&file, "mine\n", &repo.folders);
    assert_eq!(saved, Err(CantSave::ChangedOnDisk));
    assert_eq!(fs::read(&path).unwrap(), b"from the Writer\n");
    assert_eq!(repo.names(), ["net.ts"]);
}

#[test]
fn a_deleted_file_is_not_saved_through_a_link() {
    let repo = Repo::new();
    let outside = repo.root.join("outside");
    fs::create_dir(&outside).unwrap();
    fs::create_dir(repo.folder.join("lib")).unwrap();
    let path = repo.write("lib/net.ts", b"old\n");
    let (file, _) = repo.open(&path);
    fs::remove_dir_all(repo.folder.join("lib")).unwrap();
    symlink(&outside, repo.folder.join("lib")).unwrap();
    assert!(save_again(&file, "mine\n", &repo.folders).is_err());
    assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
}

#[test]
fn a_file_of_a_worktree_that_is_gone_says_so() {
    let repo = Repo::new();
    let path = repo.write("net.ts", b"old\n");
    let (file, _) = repo.open(&path);
    fs::remove_dir_all(&repo.folder).unwrap();
    let saved = save_again(&file, "mine\n", &repo.folders);
    assert_eq!(saved, Err(CantSave::Failed(FOLDER_GONE.to_string())));
    assert!(!repo.folder.exists());
}
