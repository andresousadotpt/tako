use tako_testkit::sample_task_with_a_blank;

use super::*;
use tako_protocol::arm::ArmId;
use tako_protocol::blank::BlankState;
use tako_protocol::storage::RepoId;

const YOUR_BLANK: &str = "Your blank · ⌃Space shows names";

impl Repo {
    fn with_a_part_of_yours(line: u32, name: &str, cx: &mut TestAppContext) -> Repo {
        let repo = Repo::with_two_names(cx);
        let mut task = sample_task_with_a_blank(BlankState::Open);
        let blank = task.blank.as_mut().unwrap();
        blank.by.arm = ArmId("writer".to_string());
        blank.repo = RepoId("github.com/acme/api".to_string());
        blank.path = NET.to_string();
        blank.line = line;
        blank.name = name.to_string();
        let changed = json!({"session": "api", "task": task});
        let takod = &repo.harness.takod;
        takod.notify_app(method::TASK_CHANGED, Some(changed));
        cx.run_until_parked();
        repo
    }

    fn says_its_your_blank(&self, cx: &mut TestAppContext) -> bool {
        let editor = self.editor(cx);
        let note = cx.read_entity(&editor, |editor, cx| editor.your_part_text(cx));
        note.as_deref() == Some(YOUR_BLANK)
    }
}

#[gpui::test]
fn in_your_blank_only_the_key_opens_the_list(cx: &mut TestAppContext) {
    let repo = Repo::with_a_part_of_yours(4, "", cx);
    assert!(repo.says_its_your_blank(cx));
    repo.type_and_wait("w", cx);
    assert_eq!(repo.list_of_names(cx), None);
    repo.press_and_wait("ctrl-space", cx);
    assert!(repo.list_of_names(cx).is_some());
    repo.finds_names(&["wait", "window"], 2);
    repo.type_and_wait("i", cx);
    assert!(repo.list_of_names(cx).is_some());
}

#[gpui::test]
fn outside_your_blank_the_list_opens_as_you_type(cx: &mut TestAppContext) {
    let repo = Repo::with_a_part_of_yours(1, "sleep", cx);
    assert!(!repo.says_its_your_blank(cx));
    repo.type_and_wait("w", cx);
    assert!(repo.list_of_names(cx).is_some());
}
