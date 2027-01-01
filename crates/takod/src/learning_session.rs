mod form;
mod learning_run;
mod pick;
mod pretest;
mod prompt;
mod your_part;

pub use learning_run::{LearningRun, checked, shown};
pub use pick::{Pick, Place};
pub use pretest::{
    AskedQuestion, FromTheCoach, PRETEST, answer as answer_pretest, asks_when_it_is_time, is_asked,
    is_kept_from_you, is_still_to_come, isnt_ready,
};
pub use prompt::{CodeGoes, ForAnArm, for_an_arm, leave_another};
pub use your_part::{
    answer as answer_your_part, form_for, has_its_own_version, is_checked as your_part_is_checked,
    is_left as your_part_is_left, is_refused_once, isnt_checked, keeps_its_version,
    says_there_is_none, size_for, stays_out_of_pull_requests, there_is_none,
};

const MOST_FILES: usize = 10;
const MOST_CONCEPTS: usize = 3;
