use std::path::PathBuf;

use tako_app::live_sessions::LiveSession;
use tako_protocol::arm::ArmId;
use tako_protocol::session::{ArmState, SessionArm};
use tako_protocol::trust::{ArmConfig, TrustPlace};

use super::question::{ArmQuestion, Question, UntilYouTrust};
use super::reports::{TrustReports, file_name, needs_your_answer};
use super::round::Round;
use crate::labels;

#[derive(Debug, Clone, PartialEq)]
pub enum Stage {
    AsksAboutTheFolder(Question),
    AsksAboutTheArm(Question),
    ShowsTheThread(Option<Notice>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub title: String,
    pub detail: String,
    pub answer: Answer,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Review(TrustPlace),
    StartAgain(ArmId),
}

pub struct Scene<'a> {
    pub reports: &'a TrustReports,
    pub folders: &'a [PathBuf],
    pub live: Option<&'a LiveSession>,
    pub shown: Option<&'a ArmId>,
    pub round: &'a Round,
    pub agent_of: &'a dyn Fn(&ArmId) -> String,
}

impl Scene<'_> {
    pub fn stage(&self) -> Stage {
        if let Some(asked) = self.reports.open_folder(self.folders) {
            return Stage::AsksAboutTheFolder(Question {
                asked: asked.clone(),
                arm: None,
            });
        }
        match self.question_about_the_shown_arm() {
            Some(question) => Stage::AsksAboutTheArm(question),
            None => Stage::ShowsTheThread(self.notice()),
        }
    }

    fn question_about_the_shown_arm(&self) -> Option<Question> {
        let info = self.live?.info();
        let shown = self.shown?;
        let waiting = self.reports.waiting_arms(info);
        if !waiting.contains(shown) {
            return None;
        }
        let asked = self.reports.open(&TrustPlace::from(shown))?;
        Some(Question {
            asked: asked.clone(),
            arm: Some(ArmQuestion {
                arm: shown.clone(),
                agent: (self.agent_of)(shown),
                until_you_trust: until_you_trust(self.live?.arm_info(shown)?),
                progress: self.round.progress(),
                next: waiting.into_iter().filter(|arm| arm != shown).collect(),
            }),
        })
    }

    fn notice(&self) -> Option<Notice> {
        self.folder_is_off()
            .or_else(|| self.arm_works_without_its_config())
            .or_else(|| self.arm_can_start_again())
    }

    fn folder_is_off(&self) -> Option<Notice> {
        let place = self.reports.folder_put_off(self.folders)?;
        let TrustPlace::Folder(folder) = &place else {
            return None;
        };
        Some(Notice {
            title: format!(
                "The config in {} is off until you trust it.",
                file_name(folder)
            ),
            detail: "The code still works.".to_string(),
            answer: Answer::Review(place),
        })
    }

    fn arm_works_without_its_config(&self) -> Option<Notice> {
        let arm = self.shown_or_first(self.reports.arms_put_off(self.live?.info()))?;
        Some(Notice {
            title: format!("{arm} works without the config in its worktree."),
            detail: format!(
                "{} loads only your own settings until you trust it.",
                (self.agent_of)(&arm)
            ),
            answer: Answer::Review(TrustPlace::Arm(arm)),
        })
    }

    fn arm_can_start_again(&self) -> Option<Notice> {
        let live = self.live?;
        let trusted = live
            .info()
            .arms
            .iter()
            .filter(|arm| arm.state == ArmState::Running && arm.config == ArmConfig::OnAtNextStart)
            .filter(|arm| live.starting(&arm.arm).is_none())
            .map(|arm| arm.arm.clone())
            .collect();
        let arm = self.shown_or_first(trusted)?;
        Some(Notice {
            title: format!("You trusted the config in {arm}'s worktree."),
            detail: format!("{arm} uses it after it starts again. It keeps its history."),
            answer: Answer::StartAgain(arm),
        })
    }

    fn shown_or_first(&self, arms: Vec<ArmId>) -> Option<ArmId> {
        let shown = self.shown.filter(|shown| arms.contains(shown)).cloned();
        shown.or_else(|| arms.into_iter().next())
    }
}

impl Answer {
    pub fn label(&self) -> &'static str {
        match self {
            Answer::Review(_) => labels::REVIEW,
            Answer::StartAgain(_) => labels::START_AGAIN,
        }
    }
}

fn until_you_trust(arm: &SessionArm) -> UntilYouTrust {
    if !needs_your_answer(arm) {
        UntilYouTrust::CliStaysClosed
    } else if arm.state == ArmState::Failed {
        UntilYouTrust::DoesntStart
    } else {
        UntilYouTrust::WorksWithoutIt
    }
}

pub fn what_to_review(
    reports: &TrustReports,
    live: &LiveSession,
    arm: &ArmId,
) -> Option<TrustPlace> {
    if live.arm_info(arm).is_some_and(needs_your_answer) {
        return Some(TrustPlace::from(arm));
    }
    reports.folder_put_off(&live.info().folders)
}
