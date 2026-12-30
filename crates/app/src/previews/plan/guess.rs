use tako_protocol::guess::{AnswerWith, Guess, GuessAnswer, GuessState};
use tako_protocol::task::Confidence;

use tako_testkit::{LoopMoment, sample_loop};

use super::*;

const MOCKUP: &str = "238-guess";
const EASIER: &str = "244-easier-question";
const ANSWERS: [&str; 3] = [
    "Around every fetch, in one wrapper",
    "Only in push(), not in pull()",
    "In the queue worker that calls sync",
];
const SAID: &str = "I add withRetry() to push() in src/sync/client.ts.";

fn choices() -> AnswerWith {
    AnswerWith::Choice {
        choices: ANSWERS.map(str::to_string).to_vec(),
    }
}

fn asked(question: &str, answer_with: AnswerWith, state: GuessState) -> Scene {
    let mut task = with_repos_of_acme(sample_loop(LoopMoment::Running));
    task.guess = Some(Guess {
        question: question.to_string(),
        answer_with,
        state,
        seconds: 0,
        arms_before: Vec::new(),
        found_by: None,
    });
    Scene {
        said: Some(SAID),
        ..Scene::of(task)
    }
}

fn where_will_it_go(state: GuessState) -> Scene {
    asked("Where will the retry go?", choices(), state)
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn guess_screens() {
    let open = || where_will_it_go(GuessState::Open);
    preview_scene("238-pick-one", MOCKUP, open());
    let picked = Scene {
        acts: vec![Act::Press("2")],
        ..open()
    };
    preview_scene("238-how-sure", MOCKUP, picked);
    let something_else = Scene {
        acts: vec![Act::Press("4")],
        ..open()
    };
    preview_scene("238-something-else", MOCKUP, something_else);
    let words = asked(
        "What do you think the cause is?",
        AnswerWith::Words,
        GuessState::Open,
    );
    preview_scene("238-your-own-words", MOCKUP, words);
    let files = asked(
        "Which files will this touch?",
        AnswerWith::Files,
        GuessState::Open,
    );
    preview_scene("238-files", MOCKUP, files);
    let yes_or_no = || {
        let question = "Will this change the API?";
        asked(question, AnswerWith::YesOrNo, GuessState::Open)
    };
    preview_scene("244-yes-or-no", EASIER, yes_or_no());
    let no = Scene {
        acts: vec![Act::Press("2")],
        ..yes_or_no()
    };
    preview_scene("244-how-sure", EASIER, no);
    let guessed = GuessState::Guessed {
        answer: GuessAnswer::Choice { choice: 1 },
        confidence: Confidence::FairlySure,
    };
    preview_scene("238-your-guess", MOCKUP, where_will_it_go(guessed));
    preview_scene("238-no-guess", MOCKUP, where_will_it_go(GuessState::Gap));
    let smallest = Scene {
        window: (1_180., 860.),
        ..open()
    };
    preview_scene("238-smallest-window", MOCKUP, smallest);
}
