use std::os::unix::fs::MetadataExt;

use tako_protocol::language_server::{
    CantEditReason, EditBase, EditSet, FileEdits, SpanEdit, TextSpan,
};
use tako_testkit::{places_of, rename_in};

use super::*;

mod applying;
mod field;
mod files;
mod refactoring;
mod undoing;

const CAN_RENAME: &str = method::LANGUAGE_SERVER_CAN_RENAME;
const MAKE_EDITS: &str = method::LANGUAGE_SERVER_MAKE_EDITS;
const PREVIEW: &str = "edit-preview";
const FIELD: &str = "rename-field";
const POLL: &str = "lib/poll.ts";
const POLL_TEXT: &str = "import { sleep } from \"./time\"\nsleep(5)\n";
const THREE_FILES: [&str; 3] = [TIME, NET, POLL];

fn renamed(text: &str) -> String {
    text.replace("sleep", "pause")
}

fn hash_of(text: &str) -> EditBase {
    EditBase::Hash(blake3::hash(text.as_bytes()).to_hex().to_string())
}

impl Repo {
    fn with_a_name_in_three_files(cx: &mut TestAppContext) -> Repo {
        let repo = Repo::with_a_server("typescript", "running", cx);
        fs::write(repo.file(POLL), POLL_TEXT).unwrap();
        repo.press("down down cmd-right left left left left left left", cx);
        repo.harness
            .takod
            .set_name_to_rename(places_of("sleep", NET_TEXT)[1]);
        repo
    }

    fn version_in_takod(&self, path: &str) -> i32 {
        let sent = [method::LANGUAGE_SERVER_OPEN, method::LANGUAGE_SERVER_EDIT];
        let sent = sent.iter().flat_map(|method| self.sent(method));
        let of_this_file = sent.filter(|sent| sent["path"] == json!(self.file(path)));
        let versions = of_this_file.filter_map(|sent| sent["version"].as_i64());
        versions.max().unwrap() as i32
    }

    fn open_text(&self, path: &str, cx: &mut TestAppContext) -> Option<String> {
        let (editor, path) = (self.editor(cx), self.file(path));
        cx.read_entity(&editor, |editor, cx| {
            let session = editor.shown_file()?.key.session.clone();
            let texts = editor.kept_texts(&session, cx);
            texts.into_iter().find(|text| text.0 == path)
        })
        .map(|(_, text)| text)
    }

    fn rename_edits(&self, path: &str, cx: &mut TestAppContext) -> FileEdits {
        let (base, text) = match self.open_text(path, cx) {
            Some(text) => (EditBase::Version(self.version_in_takod(path)), text),
            None => (hash_of(&self.on_disk(path)), self.on_disk(path)),
        };
        rename_in(self.file(path), base, ["sleep", "pause"], &text)
    }

    fn answers_with(&self, files: Vec<FileEdits>) {
        let set = EditSet {
            files,
            new_name: None,
        };
        self.harness.takod.set_edit_set(Some(set));
    }

    fn renames_in(&self, paths: &[&str], cx: &mut TestAppContext) {
        let files = paths.iter().map(|path| self.rename_edits(path, cx));
        self.answers_with(files.collect());
    }

    fn type_the_new_name(&self, name: &str, cx: &mut TestAppContext) {
        self.press_and_wait("f2", cx);
        self.type_text(name, cx);
        self.press_and_wait("enter", cx);
    }

    fn previews_a_rename_in(&self, paths: &[&str], cx: &mut TestAppContext) {
        self.renames_in(paths, cx);
        self.type_the_new_name("pause", cx);
        assert!(self.sees(PREVIEW, cx), "{:?}", self.field(cx));
    }

    fn preview(&self, cx: &mut TestAppContext) -> Option<String> {
        let editor = self.editor(cx);
        cx.read_entity(&editor, |editor, cx| editor.preview_text(cx))
    }

    fn field(&self, cx: &mut TestAppContext) -> Option<String> {
        let editor = self.editor(cx);
        cx.read_entity(&editor, |editor, cx| editor.rename_field_text(cx))
    }

    fn head_of_the_preview(&self, cx: &mut TestAppContext) -> Vec<String> {
        let preview = self.preview(cx).expect("no preview shows");
        preview.lines().take(2).map(str::to_string).collect()
    }

    fn inode(&self, path: &str) -> u64 {
        fs::metadata(self.file(path)).unwrap().ino()
    }

    fn writer_works(&self, in_turn: bool, cx: &mut TestAppContext) {
        let mut info = info("api", &self.folder, &self.worktree);
        info["arms"][0]["in_turn"] = json!(in_turn);
        let takod = &self.harness.takod;
        takod.notify_app(method::SESSION_CHANGED, Some(info));
        cx.run_until_parked();
    }
}
