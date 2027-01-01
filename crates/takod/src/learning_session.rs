mod learning_run;
mod pick;
mod pretest;
mod prompt;

pub use learning_run::{LearningRun, checked, shown};
pub use pick::{Pick, Place};
pub use pretest::{
    AskedQuestion, FromTheCoach, PRETEST, after_a_restart, answer as answer_pretest,
    asks_when_it_is_time, is_asked, is_kept_from_you, is_still_to_come, isnt_ready,
};
pub use prompt::for_an_arm;

const MOST_FILES: usize = 10;
const MOST_CONCEPTS: usize = 3;
