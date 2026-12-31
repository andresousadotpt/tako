use std::fs;
use std::path::Path;

use tako_integration::arms::{Arms, rpc_error};
use tako_integration::git::repo_with_readme;
use tako_integration::{TestTakod, next_notification_named};
use tako_protocol::definition::{
    CopyOf, DefinitionCreateParams, DefinitionKind, DefinitionPlace, NewDefinitionPlace,
};
use tako_protocol::loop_change::{
    LoopChange, LoopChangeParams, LoopEdit, LoopReadParams, LoopText,
};
use tako_protocol::loop_file::{LoopEntry, LoopFileContent, LoopStage};
use tako_protocol::trust::TrustState;
use tako_protocol::{CallError, code, method};
use tako_testkit::TempHome;

struct Canvas {
    arms: Arms,
    place: DefinitionPlace,
    repo: tempfile::TempDir,
}

fn open(is_in_the_repo: bool) -> Canvas {
    let repo = repo_with_readme("# api\n");
    let arms = Arms::open(TestTakod::start_in(TempHome::new(), |_| {}), &[repo.path()]);
    let folder = repo.path().to_path_buf();
    let params = DefinitionCreateParams {
        kind: DefinitionKind::Loop,
        name: "careful".to_string(),
        place: match is_in_the_repo {
            true => NewDefinitionPlace::Repo {
                folder: folder.clone(),
            },
            false => NewDefinitionPlace::You,
        },
        copy_of: Some(CopyOf {
            name: "research".to_string(),
            place: DefinitionPlace::Shipped,
        }),
    };
    let path = arms.app.create_definition(&params).unwrap().path;
    next_notification_named(&arms.app, method::LOOP_CHANGED);
    let place = match is_in_the_repo {
        true => DefinitionPlace::Repo { folder, path },
        false => DefinitionPlace::Yours { path },
    };
    Canvas { arms, place, repo }
}

impl Canvas {
    fn read(&self) -> LoopText {
        let params = LoopReadParams {
            name: "careful".to_string(),
            place: self.place.clone(),
        };
        self.arms.app.read_loop(&params).unwrap()
    }

    fn edit(&self, hash: &str, edit: LoopEdit) -> Result<LoopText, CallError> {
        self.arms.app.change_loop(&LoopChangeParams {
            name: "careful".to_string(),
            place: self.place.clone(),
            hash: hash.to_string(),
            edit,
        })
    }

    fn change(&self, change: LoopChange) -> Result<LoopText, CallError> {
        self.edit(&self.read().hash, LoopEdit::Change { change })
    }
}

fn entries(text: &LoopText) -> &[LoopEntry] {
    match &text.content {
        LoopFileContent::Loop(fields) => &fields.entries,
        LoopFileContent::Error(error) => panic!("{}", error.message),
    }
}

fn stage_with_arms((at, entry): (usize, &LoopEntry)) -> Option<(usize, LoopStage)> {
    match entry {
        LoopEntry::Stage(stage) if !stage.arms.is_empty() => Some((at, stage.clone())),
        _ => None,
    }
}

fn with_an_arm_more(text: &LoopText, arm: &str) -> LoopChange {
    let mut stages = entries(text).iter().enumerate().filter_map(stage_with_arms);
    let (at, mut stage) = stages.next().unwrap();
    stage.arms.push(arm.to_string());
    let entry = LoopEntry::Stage(stage);
    LoopChange::Set { at, entry }
}

#[test]
fn a_change_on_the_canvas_changes_one_line_of_the_file() {
    let canvas = open(false);
    let before = canvas.read();
    assert_eq!(entries(&before).len(), before.entry_lines.len());
    let after = canvas.change(with_an_arm_more(&before, "reader")).unwrap();
    next_notification_named(&canvas.arms.app, method::LOOP_CHANGED);

    let on_disk = fs::read_to_string(after.path.as_ref().unwrap()).unwrap();
    assert_eq!(on_disk, after.text);
    assert_eq!(
        after.text,
        before
            .text
            .replace("arms: [researcher]", "arms: [researcher, reader]")
    );
    assert_eq!(after, canvas.read());
    assert_ne!(after.hash, before.hash);
}

#[test]
fn a_change_on_the_canvas_reaches_a_loop_with_its_stages_on_one_line() {
    let canvas = open(false);
    let text = "name: careful\nstages: [{stage: plan, arms: [splitter]}, {stage: write, arms: [writer]}] # short\n";
    let typed = LoopEdit::Text {
        text: text.to_string(),
    };
    let before = canvas.edit(&canvas.read().hash, typed).unwrap();

    let after = canvas.change(with_an_arm_more(&before, "reader")).unwrap();

    let on_disk = fs::read_to_string(after.path.as_ref().unwrap()).unwrap();
    assert_eq!(on_disk, after.text);
    assert_eq!(
        after.text,
        "name: careful\nstages: # short\n    - stage: plan\n      arms: [splitter, reader]\n    - stage: write\n      arms: [writer]\n"
    );
    assert_eq!(entries(&after).len(), after.entry_lines.len());
    assert_eq!(after, canvas.read());
}

#[test]
fn an_arm_moves_in_one_change_and_the_old_text_brings_it_back() {
    let canvas = open(false);
    let text = "name: careful\nstages:\n    - stage: write\n      arms: [writer]\n    - stage: test\n      arms: [tester] # it runs the tests\n    - stage: review\n      arms: [reviewer]\n";
    let typed = LoopEdit::Text {
        text: text.to_string(),
    };
    let before = canvas.edit(&canvas.read().hash, typed.clone()).unwrap();
    let add = {
        let (at, mut review) = entries(&before)
            .iter()
            .enumerate()
            .filter_map(stage_with_arms)
            .next_back()
            .unwrap();
        review.arms.push("tester".to_string());
        let entry = LoopEntry::Stage(review);
        LoopChange::Set { at, entry }
    };
    let changes = vec![add, LoopChange::Remove { at: 1 }];

    let after = canvas
        .edit(&before.hash, LoopEdit::Changes { changes })
        .unwrap();

    let on_disk = fs::read_to_string(after.path.as_ref().unwrap()).unwrap();
    assert_eq!(on_disk, after.text);
    assert_eq!(
        after.text,
        "name: careful\nstages:\n    - stage: write\n      arms: [writer]\n    - stage: review\n      arms: [reviewer, tester]\n"
    );
    assert_eq!(canvas.edit(&after.hash, typed).unwrap(), before);
}

#[test]
fn a_change_you_made_by_hand_isnt_lost() {
    let canvas = open(false);
    let seen = canvas.read();
    let path = seen.path.clone().unwrap();
    let by_hand = format!("# Mine\n{}", seen.text);
    fs::write(&path, &by_hand).unwrap();

    let change = LoopChange::Remove { at: 1 };
    let refused = canvas.edit(&seen.hash, LoopEdit::Change { change });
    assert_eq!(rpc_error(refused).code, code::LOOP_CHANGED);
    assert_eq!(fs::read_to_string(&path).unwrap(), by_hand);
    let after = canvas.change(LoopChange::Remove { at: 1 }).unwrap();
    assert!(after.text.starts_with("# Mine\n"));
}

#[test]
fn a_change_to_a_repos_loop_asks_for_no_trust_again() {
    let canvas = open(true);
    let before = canvas.read();
    canvas.change(with_an_arm_more(&before, "reader")).unwrap();
    let trust = canvas.arms.app.get_repo_trust(canvas.repo.path()).unwrap();
    assert_eq!(trust.state, TrustState::Trusted);
    assert!(is_there(canvas.repo.path(), "[researcher, reader]"));
}

fn is_there(repo: &Path, text: &str) -> bool {
    fs::read_to_string(repo.join(".tako/loops/careful.yaml"))
        .unwrap()
        .contains(text)
}

#[test]
fn text_you_type_is_saved_with_its_mistake_and_the_line_is_named() {
    let canvas = open(false);
    let before = canvas.read();
    let text = before.text.replace("[reviewer]", "[reveiwer]");
    let after = canvas.edit(&before.hash, LoopEdit::Text { text: text.clone() });
    let after = after.unwrap();
    assert_eq!(after.text, text);
    let LoopFileContent::Error(error) = &after.content else {
        panic!("no arm has that name");
    };
    assert_eq!(error.message, "No arm is named reveiwer.");
    let line = error.line.unwrap() as usize;
    assert!(text.lines().nth(line - 1).unwrap().contains("reveiwer"));

    let refused = canvas.change(LoopChange::Remove { at: 9 });
    assert_eq!(rpc_error(refused).message, "The loop has no such stage.");
}

#[test]
fn a_loop_that_tako_ships_can_be_read_and_not_changed() {
    let mut canvas = open(false);
    canvas.place = DefinitionPlace::Shipped;
    let params = LoopReadParams {
        name: "feature".to_string(),
        place: DefinitionPlace::Shipped,
    };
    let feature = canvas.arms.app.read_loop(&params).unwrap();
    assert_eq!(feature.path, None);
    assert_eq!(entries(&feature).len(), feature.entry_lines.len());
    let refused = canvas.arms.app.change_loop(&LoopChangeParams {
        name: "feature".to_string(),
        place: DefinitionPlace::Shipped,
        hash: feature.hash,
        edit: LoopEdit::Change {
            change: LoopChange::Remove { at: 0 },
        },
    });
    assert_eq!(
        rpc_error(refused).message,
        "tako ships this loop. Change a copy."
    );
}
