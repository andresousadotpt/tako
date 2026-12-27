use tako_protocol::task::{PlanChangedData, PlanChangedReason};
use tako_protocol::types::InvalidParamsData;
use tako_protocol::{CallError, RpcError, code};

use crate::labels;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tried {
    SaveStep { number: usize, repo: Option<String> },
    AddStep { repo: Option<String> },
    MoveStep(usize),
    SkipStep(usize),
    RestoreStep(usize),
    UseSteps,
    TryAgain,
    Go,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trouble {
    pub text: String,
    pub needs_only_a_look: bool,
}

impl Trouble {
    pub fn of(tried: &Tried, error: &CallError) -> Trouble {
        match changed_meanwhile(error) {
            Some(PlanChangedReason::StepStarted | PlanChangedReason::ArmStarted) => {
                look_again(labels::task::STEP_STARTED)
            }
            Some(PlanChangedReason::Revision | PlanChangedReason::State) => {
                look_again(labels::task::PLAN_CHANGED)
            }
            None => Trouble {
                text: labels::task::tako_couldnt(&what(tried), &why(tried, error)),
                needs_only_a_look: false,
            },
        }
    }
}

fn look_again(text: &str) -> Trouble {
    Trouble {
        text: text.to_string(),
        needs_only_a_look: true,
    }
}

fn changed_meanwhile(error: &CallError) -> Option<PlanChangedReason> {
    let CallError::Rpc(error) = error else {
        return None;
    };
    (error.code == code::PLAN_CHANGED).then(|| {
        error
            .data_as::<PlanChangedData>()
            .map_or(PlanChangedReason::State, |data| data.reason)
    })
}

fn what(tried: &Tried) -> String {
    match tried {
        Tried::SaveStep { number, .. } => labels::task::save_step(*number),
        Tried::AddStep { .. } => labels::task::ADD_THE_STEP.to_string(),
        Tried::MoveStep(number) => labels::task::move_step(*number),
        Tried::SkipStep(number) => labels::task::skip_step(*number),
        Tried::RestoreStep(number) => labels::task::bring_back_step(*number),
        Tried::UseSteps => labels::task::USE_THE_STEPS.to_string(),
        Tried::TryAgain => labels::task::PLAN_AGAIN.to_string(),
        Tried::Go => labels::task::START_THE_PLAN.to_string(),
    }
}

fn why(tried: &Tried, error: &CallError) -> String {
    match (tried, error) {
        (
            Tried::SaveStep {
                repo: Some(repo), ..
            }
            | Tried::AddStep { repo: Some(repo) },
            CallError::Rpc(error),
        ) if refuses_the_repo(error) => labels::task::repo_is_gone(repo),
        _ => error.to_string(),
    }
}

fn refuses_the_repo(error: &RpcError) -> bool {
    error
        .data_as::<InvalidParamsData>()
        .is_some_and(|data| data.field == "repo")
}

#[cfg(test)]
mod tests {
    use tako_protocol::storage::RepoId;

    use super::*;

    fn api() -> RepoId {
        RepoId("github.com/example/api".to_string())
    }

    fn save_step_4() -> Tried {
        Tried::SaveStep {
            number: 4,
            repo: Some("api".to_string()),
        }
    }

    fn text_of(tried: &Tried, error: RpcError) -> (String, bool) {
        let trouble = Trouble::of(tried, &CallError::Rpc(error));
        (trouble.text, trouble.needs_only_a_look)
    }

    #[test]
    fn a_plan_that_changed_needs_only_a_look() {
        for reason in [PlanChangedReason::Revision, PlanChangedReason::State] {
            assert_eq!(
                text_of(&Tried::Go, RpcError::plan_changed(reason)),
                (
                    "The plan changed after you looked at it. Look again, then press Go."
                        .to_string(),
                    true
                )
            );
        }
        assert_eq!(
            text_of(
                &Tried::SkipStep(2),
                RpcError::plan_changed(PlanChangedReason::StepStarted)
            ),
            (
                "That step already started. You can still change the steps after it.".to_string(),
                true
            )
        );
    }

    #[test]
    fn a_step_that_isnt_saved_says_why() {
        assert_eq!(
            text_of(&save_step_4(), RpcError::repo_not_in_session(&api())),
            (
                "tako couldn't save step 4: api isn't in this session anymore. Pick another repo."
                    .to_string(),
                false
            )
        );
        assert_eq!(
            text_of(&save_step_4(), RpcError::step_needs_text()).0,
            "tako couldn't save step 4: A step needs some text."
        );
    }

    #[test]
    fn an_error_names_what_you_tried() {
        for (tried, words) in [
            (Tried::AddStep { repo: None }, "add the step"),
            (Tried::MoveStep(2), "move step 2"),
            (Tried::SkipStep(2), "skip step 2"),
            (Tried::RestoreStep(2), "bring back step 2"),
            (Tried::UseSteps, "use these steps"),
            (Tried::TryAgain, "plan again"),
            (Tried::Go, "start the plan"),
        ] {
            assert_eq!(
                text_of(&tried, RpcError::step_needs_text()).0,
                format!("tako couldn't {words}: A step needs some text.")
            );
        }
    }

    #[test]
    fn a_lost_link_is_an_error_too() {
        let trouble = Trouble::of(&Tried::Go, &CallError::Closed);
        assert_eq!(
            trouble.text,
            "tako couldn't start the plan: takod closed the connection"
        );
        assert!(!trouble.needs_only_a_look);
    }
}
