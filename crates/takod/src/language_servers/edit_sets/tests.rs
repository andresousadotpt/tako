use std::collections::HashMap;
use std::fs;
use std::io;
use std::os::unix::fs::symlink;
use std::process::Command;
use std::thread;
use std::time::Duration;

use lsp_types::{
    CreateFile, DeleteFile, DocumentChangeOperation, DocumentChanges, OneOf,
    OptionalVersionedTextDocumentIdentifier, Position, Range, RenameFile, ResourceOp,
    TextDocumentEdit, TextEdit, Url,
};
use tako_protocol::language_server::{CantEditReason, CantMakeEdit, EditAction, Language};
use tako_protocol::storage::RepoId;

use super::cant_edit::NotAllowed;
use super::*;
use crate::git::test_repo::{self, TestRepo};
use crate::language_servers::choices::FolderKind;
use crate::language_servers::documents::Document;
use crate::language_servers::place::Place;
use crate::language_servers::pool::ServerKey;
use crate::language_servers::program_files::{Found, scan};
use crate::language_servers::texts::OpenText;
use crate::trust::digest::bytes_hash;

const VERSION: i32 = 4;
const CODE: &str = "let é = \"🐙\"; b\nlet c = 1;\n";
const AFTER_THE_CLOCK_STEP: Duration = Duration::from_millis(40);

struct Worktree {
    outside: tempfile::TempDir,
    home: tempfile::TempDir,
    repo: TestRepo,
    root: PathBuf,
    asked: PathBuf,
    kind: FolderKind,
    repo_id: Option<RepoId>,
}

fn worktree() -> Worktree {
    let repo = TestRepo::new();
    for path in ["src/retry.rs", "src/jobs.rs", "src/old.rs"] {
        repo.write(path, CODE);
    }
    repo.write(".gitignore", "target/\n");
    repo.commit("First");
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("lib.rs"), CODE).unwrap();
    thread::sleep(AFTER_THE_CLOCK_STEP);
    let root = repo.path().canonicalize().unwrap();
    Worktree {
        outside,
        home: tempfile::tempdir().unwrap(),
        asked: root.join("src/retry.rs"),
        repo,
        root,
        kind: FolderKind::YourFolder,
        repo_id: Some(RepoId("local/9f2c".to_string())),
    }
}

impl Worktree {
    fn write(&self, path: &str, text: &str) -> PathBuf {
        self.repo.write(path, text);
        thread::sleep(AFTER_THE_CLOCK_STEP);
        self.root.join(path)
    }

    fn texts(&self) -> KnownTexts {
        let open = OpenText {
            path: PathBuf::from("/shown/src/retry.rs"),
            key: ServerKey {
                folder: self.root.clone(),
                language: Language::Rust,
            },
            connection: 1,
            opening: 1,
            document: Document::new(VERSION, CODE.to_string()),
        };
        KnownTexts::now(vec![(self.asked.clone(), open)])
    }

    fn set(&self, edit: WorkspaceEdit) -> Result<EditSet, CantEdit> {
        self.set_with(edit, &self.texts(), None)
    }

    fn set_with(
        &self,
        edit: WorkspaceEdit,
        texts: &KnownTexts,
        old_name: Option<&OldName>,
    ) -> Result<EditSet, CantEdit> {
        let place = Place {
            folder: PathBuf::from("/shown"),
            real_folder: self.root.clone(),
            kind: self.kind,
            repo: self.repo_id.clone(),
            trusted_as: self.root.clone(),
            session_folders: Vec::new(),
        };
        let program_files = || -> io::Result<Found> { scan(&self.root, &self.root, &[]) };
        let base = Base {
            texts,
            paths: AllowedPaths {
                place: &place,
                home: self.home.path(),
                git: &test_repo::git(),
                asked: &self.asked,
                program_files: &program_files,
            },
            old_name,
        };
        edit_set(edit, &base)
    }

    fn why_not(&self, edit: WorkspaceEdit) -> (NotAllowed, usize) {
        match self.set(edit) {
            Err(CantEdit::NotAllowed { why, files, .. }) => (why, files),
            other => panic!("it isn't refused: {other:?}"),
        }
    }
}

fn change_c() -> TextEdit {
    let range = Range::new(Position::new(1, 4), Position::new(1, 5));
    TextEdit::new(range, "d".to_string())
}

fn url(path: &Path) -> Url {
    Url::from_file_path(path).unwrap()
}

fn changes(paths: &[&Path]) -> WorkspaceEdit {
    let files = paths.iter().map(|path| (url(path), vec![change_c()]));
    WorkspaceEdit::new(files.collect::<HashMap<_, _>>())
}

fn in_order(changes: Vec<DocumentChangeOperation>) -> WorkspaceEdit {
    WorkspaceEdit {
        document_changes: Some(DocumentChanges::Operations(changes)),
        ..WorkspaceEdit::default()
    }
}

fn edit(path: &Path, version: Option<i32>, edits: Vec<TextEdit>) -> DocumentChangeOperation {
    DocumentChangeOperation::Edit(TextDocumentEdit {
        text_document: OptionalVersionedTextDocumentIdentifier {
            uri: url(path),
            version,
        },
        edits: edits.into_iter().map(OneOf::Left).collect(),
    })
}

fn create(path: &Path) -> DocumentChangeOperation {
    DocumentChangeOperation::Op(ResourceOp::Create(CreateFile {
        uri: url(path),
        options: None,
        annotation_id: None,
    }))
}

fn rename(from: &Path, to: &Path) -> DocumentChangeOperation {
    DocumentChangeOperation::Op(ResourceOp::Rename(RenameFile {
        old_uri: url(from),
        new_uri: url(to),
        options: None,
        annotation_id: None,
    }))
}

fn delete(path: &Path) -> DocumentChangeOperation {
    DocumentChangeOperation::Op(ResourceOp::Delete(DeleteFile {
        uri: url(path),
        options: None,
    }))
}

#[test]
fn a_set_has_the_version_of_an_open_text_and_the_hash_of_a_file_on_disk() {
    let worktree = worktree();
    let jobs = worktree.root.join("src/jobs.rs");
    let set = worktree.set(changes(&[&jobs, &worktree.asked])).unwrap();
    let mut files = set.files;
    files.sort_by_key(|file| file.path.clone());
    let bases: Vec<(&Path, &EditBase)> = files
        .iter()
        .map(|file| (file.path.as_path(), &file.base))
        .collect();
    let hash = EditBase::Hash(bytes_hash(CODE.as_bytes()));
    let expected = [
        (Path::new("/shown/src/jobs.rs"), &hash),
        (
            Path::new("/shown/src/retry.rs"),
            &EditBase::Version(VERSION),
        ),
    ];
    assert_eq!(bases, expected);
    assert!(files.iter().all(|file| file.edits.len() == 1));
    let nothing = worktree.set(WorkspaceEdit::default());
    assert_eq!(nothing, Ok(EditSet::default()));
}

#[test]
fn a_set_is_for_the_version_the_server_had() {
    let worktree = worktree();
    let with = |version| in_order(vec![edit(&worktree.asked, version, vec![change_c()])]);
    assert!(worktree.set(with(Some(VERSION))).is_ok());
    let changed = CantEdit::Changed(worktree.asked.clone());
    assert_eq!(worktree.set(with(Some(3))), Err(changed));
    let jobs = worktree.root.join("src/jobs.rs");
    let on_disk = in_order(vec![edit(&jobs, Some(1), vec![change_c()])]);
    assert_eq!(worktree.set(on_disk), Err(CantEdit::Changed(jobs)));
}

#[test]
fn a_file_that_changed_after_the_question_is_refused() {
    let worktree = worktree();
    let jobs = worktree.root.join("src/jobs.rs");
    let texts = worktree.texts();
    assert!(worktree.set_with(changes(&[&jobs]), &texts, None).is_ok());
    fs::write(&jobs, CODE).unwrap();
    let changed = worktree.set_with(changes(&[&jobs]), &texts, None);
    assert_eq!(changed, Err(CantEdit::Changed(jobs)));
}

#[test]
fn an_open_text_must_still_be_the_same() {
    let worktree = worktree();
    let texts = worktree.texts();
    let open = |opening, version| {
        let mut open = texts.open(&worktree.asked).unwrap().clone();
        open.opening = opening;
        open.document.version = version;
        vec![(worktree.asked.clone(), open)]
    };
    assert!(texts.are_still(&open(1, VERSION)));
    assert!(!texts.are_still(&open(1, VERSION + 1)));
    assert!(!texts.are_still(&open(2, VERSION)));
    assert!(!texts.are_still(&[]));
}

#[test]
fn a_path_outside_the_worktree_is_refused() {
    let worktree = worktree();
    let outside = worktree.outside.path().canonicalize().unwrap();
    symlink(outside.join("lib.rs"), worktree.root.join("link.rs")).unwrap();
    symlink(outside.join("gone.rs"), worktree.root.join("broken.rs")).unwrap();
    symlink(&outside, worktree.root.join("folder")).unwrap();
    worktree.write("vendor/lib.rs", CODE);
    worktree.repo.write("vendor/.git", "gitdir: elsewhere\n");
    worktree.write("Hidden/lib.rs", CODE);
    for path in [
        outside.join("lib.rs"),
        PathBuf::from("/elsewhere/lib.rs"),
        worktree.root.join("link.rs"),
        worktree.root.join("broken.rs"),
        worktree.root.join("folder/lib.rs"),
        worktree.root.join("folder/new.rs"),
        worktree.root.join("folder/new/deep.rs"),
        worktree.root.join("vendor/lib.rs"),
        worktree.root.join(".git/hooks/pre-commit"),
        worktree.root.join(".GIT/config"),
    ] {
        let expected = (NotAllowed::OutsideTheWorktree, 1);
        assert_eq!(worktree.why_not(changes(&[&path])), expected, "{path:?}");
        let new = in_order(vec![create(&path)]);
        assert_eq!(worktree.why_not(new), expected, "{path:?}");
        let moved = in_order(vec![rename(&worktree.root.join("src/old.rs"), &path)]);
        assert_eq!(worktree.why_not(moved), expected, "{path:?}");
    }
    let not_a_file = Url::parse("untitled:one").unwrap();
    let edit = WorkspaceEdit::new([(not_a_file, Vec::new())].into());
    let expected = (NotAllowed::OutsideTheWorktree, 1);
    assert_eq!(worktree.why_not(edit), expected);
}

#[test]
fn one_file_outside_refuses_the_whole_set() {
    let worktree = worktree();
    let outside = worktree.outside.path().join("lib.rs");
    let jobs = worktree.root.join("src/jobs.rs");
    let other = Path::new("/elsewhere/lib.rs");
    let edit = changes(&[&worktree.asked, &jobs, &outside, other]);
    let refused = worktree.set(edit).unwrap_err();
    let action = EditAction::Rename {
        at: Default::default(),
        name: "pause".to_string(),
    };
    let error = refused.error(&action, &worktree.asked, Path::to_path_buf);
    assert_eq!(
        error.message,
        "This rename also changes 2 files outside this worktree. tako can't do that."
    );
    let data: CantMakeEdit = error.data_as().unwrap();
    assert_eq!(data.reason, CantEditReason::OutsideWorktree);
}

#[test]
fn another_arms_worktree_is_outside() {
    let mut worktree = worktree();
    let path = "worktrees/api/1/writer-1/lib.rs";
    let inside = worktree.write(path, CODE);
    assert!(worktree.set(changes(&[&inside])).is_ok());
    symlink(
        worktree.root.join("worktrees"),
        worktree.home.path().join("worktrees"),
    )
    .unwrap();
    let expected = (NotAllowed::OutsideTheWorktree, 1);
    assert_eq!(worktree.why_not(changes(&[&inside])), expected);
    worktree.kind = FolderKind::ArmsWorktree;
    assert!(worktree.set(changes(&[&inside])).is_ok());
}

#[test]
fn a_file_that_git_ignores_is_refused() {
    let worktree = worktree();
    let built = worktree.write("target/built.rs", CODE);
    let expected = (NotAllowed::IgnoredByGit, 1);
    assert_eq!(worktree.why_not(changes(&[&built])), expected);
    let new = worktree.root.join("target/deep/new.rs");
    let old = worktree.root.join("src/old.rs");
    for operation in [create(&new), rename(&old, &new), rename(&built, &old)] {
        assert_eq!(worktree.why_not(in_order(vec![operation])), expected);
    }
}

#[test]
fn a_repo_that_git_cant_read_refuses_the_set() {
    let worktree = worktree();
    fs::rename(worktree.root.join(".git"), worktree.root.join("git")).unwrap();
    let refused = worktree.set(changes(&[&worktree.root.join("src/jobs.rs")]));
    assert!(matches!(refused, Err(CantEdit::Refused(_))));
}

#[test]
fn a_folder_with_no_repo_has_no_ignored_files() {
    let mut worktree = worktree();
    let built = worktree.write("target/built.rs", CODE);
    worktree.repo_id = Some(RepoId("folder/9f2c".to_string()));
    let ignored_with_no_commit = (NotAllowed::IgnoredByGit, 1);
    assert_eq!(worktree.why_not(changes(&[&built])), ignored_with_no_commit);
    fs::rename(worktree.root.join(".git"), worktree.root.join("git")).unwrap();
    assert!(worktree.set(changes(&[&built])).is_ok());
}

#[test]
fn a_program_file_is_refused() {
    let worktree = worktree();
    let config = "include = \"../tools/extra.toml\"\n";
    worktree.repo.write(".cargo/config.toml", config);

    worktree.repo.write("tools/other.toml", CODE);
    worktree.write("tools/extra.toml", CODE);
    let old = worktree.root.join("src/old.rs");
    for path in [
        ".cargo/config.toml",
        ".CARGO/new.toml",
        "rust-toolchain",
        "sub/Rust-Toolchain.toml",
        "rust-analyzer.toml",
        "rust-project.json",
        "tools/extra.toml",
    ] {
        let path = worktree.root.join(path);
        let expected = (NotAllowed::ProgramFile, 1);
        assert_eq!(worktree.why_not(changes(&[&path])), expected, "{path:?}");
        let new = in_order(vec![create(&path)]);
        assert_eq!(worktree.why_not(new), expected, "{path:?}");
        let moved = in_order(vec![rename(&old, &path)]);
        assert_eq!(worktree.why_not(moved), expected, "{path:?}");
    }
    let other = worktree.root.join("tools/other.toml");
    assert!(worktree.set(changes(&[&other])).is_ok());
}

#[test]
fn a_delete_is_refused() {
    let worktree = worktree();
    let old = worktree.root.join("src/old.rs");
    let refused = worktree.why_not(in_order(vec![delete(&old)]));
    assert_eq!(refused, (NotAllowed::Deletes, 1));
}

#[test]
fn a_folder_or_a_file_that_is_there_is_never_replaced() {
    let worktree = worktree();
    let at = |path: &str| worktree.root.join(path);
    let why = |operation| worktree.why_not(in_order(vec![operation])).0;
    assert_eq!(why(create(&at("src/old.rs"))), NotAllowed::Replaces);
    let onto = rename(&at("src/old.rs"), &at("src/jobs.rs"));
    assert_eq!(why(onto), NotAllowed::Replaces);
    let folder = rename(&at("src"), &at("source"));
    assert_eq!(why(folder), NotAllowed::RenamesAFolder);
    let twice = in_order(vec![create(&at("a.rs")), create(&at("a.rs"))]);
    assert_eq!(worktree.why_not(twice).0, NotAllowed::Replaces);
}

#[test]
fn a_file_that_isnt_text_is_refused() {
    let worktree = worktree();
    let binary = worktree.root.join("src/binary.rs");
    fs::write(&binary, [0xff, 0xfe, 0x00]).unwrap();
    let big = worktree.root.join("src/big.rs");
    let too_big = tako_protocol::language_server::MAX_TEXT_BYTES + 1;
    fs::write(&big, "a".repeat(too_big)).unwrap();
    let pipe = worktree.root.join("src/pipe.rs");
    assert!(
        Command::new("mkfifo")
            .arg(&pipe)
            .status()
            .unwrap()
            .success()
    );
    thread::sleep(AFTER_THE_CLOCK_STEP);
    for path in [binary, big, pipe, worktree.root.join("src/gone.rs")] {
        let refused = worktree.why_not(changes(&[&path]));
        assert_eq!(refused, (NotAllowed::NotAText, 1), "{path:?}");
    }
}

#[test]
fn a_set_can_create_and_rename_files() {
    let worktree = worktree();
    let (old, new) = (
        worktree.root.join("src/old.rs"),
        worktree.root.join("a/b.rs"),
    );
    let time = worktree.root.join("src/time.rs");
    let first = TextEdit::new(Range::default(), "pub fn now() {}\n".to_string());
    let set = worktree.set(in_order(vec![
        create(&time),
        edit(&time, None, vec![first]),
        edit(&old, None, vec![change_c()]),
        rename(&old, &new),
    ]));
    let files = set.unwrap().files;
    assert_eq!(files[0].path, Path::new("/shown/src/time.rs"));
    assert_eq!(files[0].base, EditBase::Create);
    assert_eq!(files[1].path, Path::new("/shown/a/b.rs"));
    let from = Some(PathBuf::from("/shown/src/old.rs"));
    assert_eq!(files[1].rename_from, from);
    assert_eq!(files[1].base, EditBase::Hash(bytes_hash(CODE.as_bytes())));
    assert_eq!(files[1].edits.len(), 1);
    let after = in_order(vec![rename(&old, &new), edit(&new, None, vec![change_c()])]);
    assert_eq!(worktree.set(after).unwrap().files[0].edits.len(), 1);
    for confusing in [
        vec![rename(&old, &new), edit(&old, None, vec![change_c()])],
        vec![
            edit(&old, None, vec![change_c()]),
            rename(&old, &new),
            edit(&new, None, vec![change_c()]),
        ],
    ] {
        assert_eq!(worktree.set(in_order(confusing)), Err(CantEdit::OutOfOrder));
    }
}

#[test]
fn edits_of_one_file_that_overlap_refuse_the_set() {
    let worktree = worktree();
    let jobs = worktree.root.join("src/jobs.rs");
    let twice = in_order(vec![
        edit(&jobs, None, vec![change_c()]),
        edit(&jobs, None, vec![change_c()]),
        edit(&worktree.asked, None, vec![change_c()]),
    ]);
    assert_eq!(worktree.set(twice), Err(CantEdit::Overlap(jobs)));
}

#[test]
fn a_rename_only_replaces_the_old_name() {
    let worktree = worktree();
    let jobs = worktree.root.join("src/jobs.rs");
    let texts = worktree.texts();
    let set = |old: &str| {
        let old = OldName(old.to_string());
        worktree.set_with(changes(&[&jobs]), &texts, Some(&old))
    };
    assert!(set("c").is_ok());
    assert_eq!(set("e"), Err(CantEdit::Changed(jobs.clone())));
}

#[test]
fn the_file_can_come_through_a_link() {
    let worktree = worktree();
    let link = worktree.root.join("same.rs");
    symlink(&worktree.asked, &link).unwrap();
    assert!(changes_only(&changes(&[&link]), &worktree.asked));
    assert!(changes_at(
        &changes(&[&link]),
        &worktree.asked,
        Position::new(1, 5)
    ));
    assert!(!changes_at(
        &changes(&[&link]),
        &worktree.asked,
        Position::new(0, 5)
    ));
    let set = worktree.set(changes(&[&link])).unwrap();
    assert_eq!(set.files[0].base, EditBase::Version(VERSION));
    let jobs = worktree.root.join("src/jobs.rs");
    assert!(!changes_only(&changes(&[&jobs]), &worktree.asked));
}

#[test]
fn an_error_names_the_file_and_the_reason() {
    let asked = Path::new("/shown/retry.rs");
    let error = |cant: CantEdit| cant.error(&EditAction::OrganizeImports, asked, Path::to_path_buf);
    let changed = error(CantEdit::Changed(PathBuf::from("/shown/jobs.rs")));
    let data: CantMakeEdit = changed.data_as().unwrap();
    assert_eq!(data.reason, CantEditReason::Changed);
    assert_eq!(data.path, Path::new("/shown/jobs.rs"));
    let refused = error(CantEdit::Refused("expected “;” on line 15".to_string()));
    assert_eq!(refused.message, "expected “;” on line 15");
    let ignored = CantEdit::NotAllowed {
        why: NotAllowed::IgnoredByGit,
        path: PathBuf::from("/shown/target/a.rs"),
        files: 1,
    };
    assert_eq!(
        error(ignored).message,
        "It changes a file that git ignores."
    );
}
