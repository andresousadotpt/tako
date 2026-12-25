use std::path::PathBuf;

use tako_protocol::arm::ArmId;

use super::*;

const YOURS: &str = "week-1.txt";
const NEW_ONE: &str = "yours.txt";

struct Session {
    course: Course,
    arms: Arms,
}

impl Session {
    fn new() -> Session {
        let course = Course::new(TURN);
        let arms = course.open_as_the_app();
        Session { course, arms }
    }

    fn restart(self) -> Session {
        let Session { course, arms } = self;
        drop(arms);
        let arms = course.open_as_the_app();
        Session { course, arms }
    }

    fn turn(&self, writes: &[(&str, &str)]) -> ArmId {
        let writes: String = writes
            .iter()
            .map(|(path, text)| format!("    - write: {{ path: {path}, text: \"{text}\" }}\n"))
            .collect();
        let turn = format!(
            "{LOADS}{NEW}    - expect: session/prompt\n{writes}    - text: Done\n    - end_turn\n"
        );
        self.course.agent.write_script(&turn);
        start_and_end_the_turn(&self.arms)
    }

    fn write(&self, name: &str, text: &str) {
        fs::write(self.course.folder.path().join(name), text).unwrap();
    }

    fn text(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.course.folder.path().join(name)).ok()
    }

    fn params(&self) -> FolderUndoParams {
        undo(self.course.folder.path(), &self.arms)
    }

    fn undo_all(&self) -> Result<PutBack, CallError> {
        self.arms.app.undo_in_folder(&self.params())
    }

    fn question(&self) -> YourChangesData {
        asked(self.undo_all())
    }

    fn undo_and_lose(&self) -> PutBack {
        let lose = FolderUndoParams {
            lose_yours: self.question().revision,
            ..self.params()
        };
        self.arms.app.undo_in_folder(&lose).unwrap()
    }

    fn undo_and_keep(&self) -> PutBack {
        let keep = FolderUndoParams {
            keep_yours: true,
            ..self.params()
        };
        self.arms.app.undo_in_folder(&keep).unwrap()
    }

    fn redo(&self) {
        redo(self.course.folder.path(), &self.arms).unwrap();
    }

    fn store(&self) -> PathBuf {
        self.course.wait_for_the_first_copy(&self.arms)
    }
}

#[test]
fn an_edit_from_before_a_later_turn_asks_and_names_the_arm_before_it() {
    let session = Session::new();
    let first = session.turn(&[("notes.txt", "arm")]);
    session.write(YOURS, "yours");
    let second = session.turn(&[("later.txt", "arm")]);
    assert_ne!(first, second);
    let question = session.question();
    assert_eq!(question.files, [YOURS]);
    assert_eq!(question.after, Some(first.clone()));
    assert_eq!(session.text(YOURS).unwrap(), "yours");

    session.write(NEW_ONE, "yours");
    let question = session.question();
    assert_eq!(question.files, [YOURS, NEW_ONE]);
    assert_eq!(question.after, Some(first));
}

#[test]
fn an_edit_that_an_arm_changed_after_you_still_asks() {
    let session = Session::new();
    let first = session.turn(&[("notes.txt", "arm")]);
    session.write(YOURS, "yours");
    session.turn(&[(YOURS, "yours and the arm's")]);
    session.turn(&[(YOURS, "the arm's")]);
    let question = session.question();
    assert_eq!(question.files, [YOURS]);
    assert_eq!(question.after, Some(first));
}

#[test]
fn a_file_back_at_the_base_is_no_longer_yours() {
    let session = Session::new();
    session.turn(&[(YOURS, "arm")]);
    session.write(YOURS, "yours");
    session.turn(&[("notes.txt", "arm")]);
    let done = session.undo_and_lose();
    assert_eq!(done.files, ["notes.txt", YOURS]);
    session.turn(&[(YOURS, "arm, again"), ("notes.txt", "arm, again")]);
    let done = session.undo_all().unwrap();
    assert_eq!(done.files, ["notes.txt", YOURS]);
}

#[test]
fn after_an_undo_and_a_redo_only_your_files_ask() {
    let session = Session::new();
    session.turn(&[("notes.txt", "arm")]);
    session.write(YOURS, "yours");
    session.turn(&[("later.txt", "arm")]);
    session.write(NEW_ONE, "yours");
    session.undo_and_lose();
    session.redo();
    assert_eq!(session.question().files, [YOURS, NEW_ONE]);
    session.turn(&[("notes.txt", "arm, again")]);
    assert_eq!(session.question().files, [YOURS, NEW_ONE]);
}

#[test]
fn a_turn_that_changes_nothing_between_undo_and_redo_counts_for_nothing() {
    let session = Session::new();
    session.turn(&[("notes.txt", "arm")]);
    session.write(YOURS, "yours");
    session.turn(&[("later.txt", "arm")]);
    session.undo_and_lose();
    session.turn(&[]);
    session.redo();
    assert_eq!(session.question().files, [YOURS]);
    session.turn(&[("notes.txt", "arm, again")]);
    assert_eq!(session.question().files, [YOURS]);
}

#[test]
fn a_file_you_kept_stays_yours() {
    let session = Session::new();
    session.turn(&[("notes.txt", "arm")]);
    session.write(YOURS, "yours");
    assert_eq!(session.undo_and_keep().files, ["notes.txt"]);
    session.turn(&[("later.txt", "arm")]);
    assert_eq!(session.question().files, [YOURS]);
    assert_eq!(session.undo_and_keep().files, ["later.txt"]);
    assert_eq!(session.text(YOURS).unwrap(), "yours");
}

#[test]
fn your_files_are_still_yours_after_takod_starts_again() {
    let session = Session::new();
    let first = session.turn(&[("notes.txt", "arm")]);
    session.write(YOURS, "yours");
    let session = session.restart();
    session.turn(&[("later.txt", "arm")]);
    let session = session.restart();
    let question = session.question();
    assert_eq!(question.files, [YOURS]);
    assert_eq!(question.after, Some(first));
}

#[test]
fn after_the_store_broke_your_files_count_from_the_new_base() {
    let session = Session::new();
    session.turn(&[("notes.txt", "arm")]);
    session.write(YOURS, "yours");
    fs::remove_dir_all(session.store().join("objects")).unwrap();
    session.turn(&[("later.txt", "arm")]);
    session.write(NEW_ONE, "yours");
    let third = session.turn(&[("later.txt", "arm, again")]);
    let question = session.question();
    assert_eq!(question.files, [NEW_ONE]);
    assert_ne!(question.after, Some(third));
    assert_eq!(session.undo_and_lose().files, ["later.txt", NEW_ONE]);
    assert_eq!(session.text(YOURS).unwrap(), "yours");
}

#[test]
fn with_the_list_of_your_files_lost_every_file_asks() {
    let session = Session::new();
    let first = session.turn(&[("notes.txt", "arm")]);
    session.write(YOURS, "yours");
    session.turn(&[("later.txt", "arm")]);
    fs::write(session.store().join("info/tako-yours"), "?").unwrap();
    let question = session.question();
    assert_eq!(question.files, ["later.txt", "notes.txt", YOURS]);
    assert_eq!(question.after, Some(first));
    session.turn(&[("last.txt", "arm")]);
    assert_eq!(session.question().files, ["later.txt", "notes.txt", YOURS]);
}
