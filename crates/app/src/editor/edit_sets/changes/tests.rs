use tako_protocol::language_server::{TextPlace, TextSpan};
use tempfile::TempDir;

use super::*;

struct Repo {
    _root: TempDir,
    folder: PathBuf,
    folders: SessionFolders,
}

fn hash_of(text: &str) -> EditBase {
    EditBase::Hash(blake3::hash(text.as_bytes()).to_hex().to_string())
}

fn at_the_start(text: &str) -> SpanEdit {
    let at = TextPlace { line: 0, column: 0 };
    SpanEdit {
        span: TextSpan { start: at, end: at },
        text: text.to_string(),
    }
}

impl Repo {
    fn new() -> Repo {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().canonicalize().unwrap().join("repo");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("a"), "a\n").unwrap();
        Repo {
            folders: SessionFolders::with(&[(&folder, true)]),
            _root: root,
            folder,
        }
    }

    fn open(&self, now: &str) -> OpenText {
        let (disk, saved) = file_store::open(&self.folder.join("a"), &self.folders).unwrap();
        OpenText {
            is_unsaved: now != saved,
            now: Rope::from(now),
            saved: Rope::from(saved),
            disk,
            version: Some(3),
        }
    }

    fn edits(&self, name: &str, base: EditBase) -> FileEdits {
        FileEdits {
            path: self.folder.join(name),
            base,
            rename_from: None,
            edits: vec![at_the_start("new\n")],
        }
    }

    fn read(&self, open: Option<OpenText>, file: FileEdits) -> Result<FileChange, CantRead> {
        let open = open.map(|text| (self.folder.join("a"), text));
        let sources = Sources {
            open: open.into_iter().collect(),
            folders: &self.folders,
        };
        let set = EditSet {
            files: vec![file],
            new_name: None,
        };
        sources.read(set).map(|mut files| files.remove(0))
    }
}

#[test]
fn an_unsaved_file_is_never_written() {
    let repo = Repo::new();
    let open = repo.open("mine\n");
    let change = repo.read(Some(open), repo.edits("a", EditBase::Version(3)));
    let change = change.unwrap();
    assert_eq!(change.after, "new\nmine\n");
    assert_eq!(change.steps, []);
    assert!(change.stays_unsaved);
}

#[test]
fn a_saved_and_a_closed_file_are_written() {
    let repo = Repo::new();
    let open = repo.open("a\n");
    let with_the_open_text = repo.read(Some(open), repo.edits("a", EditBase::Version(3)));
    let from_the_disk = repo.read(None, repo.edits("a", hash_of("a\n")));
    for change in [with_the_open_text, from_the_disk] {
        let change = change.unwrap();
        assert_eq!(change.after, "new\na\n");
        assert_eq!(change.steps.len(), 1);
        assert!(!change.stays_unsaved);
    }
}

#[test]
fn a_set_for_another_text_is_refused() {
    let repo = Repo::new();
    let path = repo.folder.join("a");
    let changed = Err(CantRead::Changed(path.clone()));
    let another_version = repo.edits("a", EditBase::Version(2));
    assert_eq!(repo.read(Some(repo.open("a\n")), another_version), changed);
    let another_hash = || repo.edits("a", hash_of("b\n"));
    assert_eq!(repo.read(Some(repo.open("a\n")), another_hash()), changed);
    assert_eq!(repo.read(None, another_hash()), changed);
    let a_new_file = repo.edits("a", EditBase::Create);
    assert_eq!(repo.read(Some(repo.open("a\n")), a_new_file), changed);
    let of_the_disk = repo.edits("a", hash_of("a\n"));
    let unsaved = Err(CantRead::HasUnsavedText(path));
    assert_eq!(repo.read(Some(repo.open("mine\n")), of_the_disk), unsaved);
}

#[test]
fn a_path_outside_the_session_is_refused() {
    let repo = Repo::new();
    let outside = repo.edits("../outside", EditBase::Create);
    let path = repo.folder.parent().unwrap().join("outside");
    let new = FileEdits { path, ..outside };
    let mut moved = repo.edits("a", hash_of("a\n"));
    moved.rename_from = Some(moved.path.clone());
    moved.path = new.path.clone();
    std::fs::write(&new.path, "a\n").unwrap();
    let old = FileEdits {
        base: hash_of("a\n"),
        ..new.clone()
    };
    for file in [new, moved, old] {
        assert_eq!(repo.read(None, file), Err(CantRead::DoesntFit));
    }
}

#[test]
fn a_change_and_the_change_back_give_the_old_text() {
    let repo = Repo::new();
    let change = repo.read(None, repo.edits("a", hash_of("a\n"))).unwrap();
    let back = change.clone().back();
    assert_eq!((&back.before, &back.after), (&change.after, &change.before));
    let edit = back.edit.as_ref().unwrap();
    assert_eq!(edit.apply(&back.before), back.after);
    assert_eq!(back.back(), change);
}
