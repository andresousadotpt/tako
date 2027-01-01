use std::collections::BTreeMap;

use gpui::App;
use jiff::Timestamp;
use jiff::tz::TimeZone;
use tako_app::live_sessions::LiveSession;
use tako_protocol::session::{ArmState, SessionArm};
use tako_protocol::task::{LoopRun, LoopRunState, LoopStopped, RunStageArmState};
use tako_protocol::types::{SessionId, SessionSummary, WaitsFor};

use crate::connection::Connection;
use crate::labels;
use crate::labels::task::NameOfRepo;
use crate::learning_session::steps::what_a_lesson_waits_for;
use crate::link_state::arms_working;
use crate::parts::repo_badge::name_of_repo;
use crate::pull_requests::sidebar_line;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Asking,
    Failed,
    Working,
    Quiet,
    Ready,
    Past,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusLine {
    pub tone: Tone,
    pub text: String,
}

pub fn lines(connection: &Connection, cx: &App) -> BTreeMap<SessionId, StatusLine> {
    connection
        .sessions()
        .iter()
        .filter_map(|summary| Some((summary.session.clone(), line(summary, connection, cx)?)))
        .collect()
}

pub fn asking_lines(connection: &Connection) -> BTreeMap<SessionId, String> {
    connection
        .sessions()
        .iter()
        .filter_map(|summary| Some((summary.session.clone(), asking(summary, connection)?)))
        .collect()
}

fn line(summary: &SessionSummary, connection: &Connection, cx: &App) -> Option<StatusLine> {
    if let Some(text) = asking(summary, connection) {
        return Some(StatusLine {
            tone: Tone::Asking,
            text,
        });
    }
    let live = connection.live_sessions().session(&summary.session);
    let flow = connection.push_flow(&summary.session);
    task_line(summary, live, &|repo| name_of_repo(repo, cx))
        .or_else(|| sidebar_line::of_the_card(flow?))
        .or_else(|| loop_line(live?))
        .or_else(|| arms_line(live?))
        .or_else(|| {
            let worktrees = connection.live_sessions().worktrees(&summary.session);
            sidebar_line::at_rest(flow?, live?.info(), worktrees)
        })
        .or_else(|| {
            let ended = summary.pull_requests_ended.as_ref()?;
            let (now, zone) = (Timestamp::now(), TimeZone::system());
            Some(sidebar_line::all_ended(ended, now, &zone))
        })
}

fn task_line(
    summary: &SessionSummary,
    live: Option<&LiveSession>,
    name_of: NameOfRepo<'_>,
) -> Option<StatusLine> {
    let task = live.and_then(|live| live.info().task.as_ref());
    let run = task.and_then(|task| task.run.as_ref());
    if let Some(text) = task.and_then(what_a_lesson_waits_for) {
        return Some(StatusLine {
            tone: Tone::Working,
            text: text.to_string(),
        });
    }
    let text = match summary.waits_for? {
        WaitsFor::Loop => {
            return Some(StatusLine {
                tone: if has_a_failed_arm(run) {
                    Tone::Failed
                } else {
                    Tone::Asking
                },
                text: labels::loop_run::waits_in_the_sidebar(run),
            });
        }
        WaitsFor::Guess => labels::guess::for_you(live.map_or(0, |live| {
            live.info().arms.iter().filter(|arm| arm.in_turn).count()
        })),
        WaitsFor::Plan => labels::task::PLAN_WAITING.to_string(),
        WaitsFor::Compare => task.map_or_else(
            || labels::task::COMPARE_READY.to_string(),
            |task| labels::task::compare_ready(task, name_of),
        ),
        WaitsFor::Permission | WaitsFor::Failed => return None,
    };
    Some(StatusLine {
        tone: Tone::Working,
        text,
    })
}

fn has_a_failed_arm(run: Option<&LoopRun>) -> bool {
    run.is_some_and(|run| {
        matches!(
            run.state,
            LoopRunState::Stopped {
                why: LoopStopped::ArmFailed { .. }
            }
        )
    })
}

fn loop_line(live: &LiveSession) -> Option<StatusLine> {
    let task = live.info().task.as_ref()?;
    let run = task.run.as_ref()?;
    if has_a_failed_arm(Some(run)) {
        return Some(StatusLine {
            tone: Tone::Failed,
            text: labels::loop_run::waits_in_the_sidebar(Some(run)),
        });
    }
    let has_trouble = live
        .info()
        .arms
        .iter()
        .any(|arm| arm.state == ArmState::Failed || live.starting(&arm.arm).is_some());
    if run.state != LoopRunState::Running || has_trouble {
        return None;
    }
    let mut working = run.stages.iter().flat_map(|stage| &stage.arms);
    let text = working.find_map(|arm| {
        let works = arm.state == RunStageArmState::Working;
        works.then(|| labels::loop_run::works_on(arm, task.plan.as_ref()))?
    })?;
    Some(StatusLine {
        tone: Tone::Working,
        text,
    })
}

fn asking(summary: &SessionSummary, connection: &Connection) -> Option<String> {
    let live = connection.live_sessions();
    let asked = live.prompts(&summary.session).next()?;
    Some(labels::prompt_meta(&asked.arm, &asked.tool_call))
}

fn arms_line(session: &LiveSession) -> Option<StatusLine> {
    let arms = &session.info().arms;
    let is_starting = |arm: &&SessionArm| session.starting(&arm.arm).is_some();
    let failed = arms
        .iter()
        .find(|arm| arm.state == ArmState::Failed && !is_starting(arm))
        .map(|arm| (Tone::Failed, labels::arm_has_failed(&arm.arm)));
    let starting = arms
        .iter()
        .find(is_starting)
        .map(|arm| (Tone::Working, labels::arm_is_starting(&arm.arm)));
    let in_turn = arms.iter().filter(|arm| arm.in_turn).count();
    let working = u32::try_from(in_turn)
        .ok()
        .filter(|count| *count > 0)
        .map(arms_working);
    let (tone, first) = failed
        .or(starting)
        .map_or((Tone::Working, None), |(tone, text)| (tone, Some(text)));
    let parts: Vec<String> = first.into_iter().chain(working).collect();
    (!parts.is_empty()).then(|| StatusLine {
        tone,
        text: parts.join(" · "),
    })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde_json::json;
    use tako_app::live_sessions::LiveSessions;
    use tako_protocol::agent::PermissionMode;
    use tako_protocol::arm::ArmId;
    use tako_protocol::method;
    use tako_protocol::session::SessionInfo;
    use tako_protocol::storage::RepoId;
    use tako_protocol::trust::ArmConfig;
    use tako_protocol::types::{SessionState, SessionTitle};
    use tako_testkit::{LoopMoment, asks_after, sample_loop, sample_task, sample_trace};

    use super::*;
    use crate::parts::repo_badge::repo_name;

    fn name_of(repo: &RepoId) -> String {
        repo_name(&repo.0).to_string()
    }

    fn arm(name: &str, state: ArmState, in_turn: bool) -> SessionArm {
        SessionArm {
            arm: ArmId(name.to_string()),
            agent: "codex".to_string(),
            repo: RepoId("github.com/acme/api".to_string()),
            worktree: Some(PathBuf::from("/worktrees").join(name)),
            branch: Some(format!("tako/api/{name}")),
            your_folder: None,
            state,
            mode: None,
            model: None,
            paused: None,
            in_turn,
            waits_for: None,
            waits_for_fetch: false,
            failure: None,
            goes_on: false,
            has_agent_session: true,
            prompt_waits: false,
            config: ArmConfig::On,
            usage: None,
        }
    }

    fn api() -> SessionId {
        SessionId("api".to_string())
    }

    fn session_with(arms: Vec<SessionArm>) -> LiveSessions {
        let mut live = LiveSessions::default();
        live.apply_session(SessionInfo {
            session: api(),
            title: SessionTitle::default(),
            folders: Vec::new(),
            scratch: None,
            repos: Vec::new(),
            mode: PermissionMode::Ask,
            only_reads: None,
            model: None,
            arms,
            first_message: None,
            task: None,
            pull_request: None,
        });
        live
    }

    fn shown(live: &LiveSessions) -> Option<(Tone, String)> {
        let line = arms_line(live.session(&api()).unwrap())?;
        Some((line.tone, line.text))
    }

    fn in_a_loop(moment: LoopMoment, arms: Vec<SessionArm>) -> LiveSessions {
        let mut live = session_with(arms);
        let mut info = live.session(&api()).unwrap().info().clone();
        info.task = Some(sample_loop(moment));
        live.apply_session(info);
        live
    }

    fn waiting_for(waits_for: WaitsFor) -> SessionSummary {
        SessionSummary {
            session: api(),
            title: SessionTitle::default(),
            folders: Vec::new(),
            scratch: None,
            state: SessionState::NeedsYou,
            waits_for: Some(waits_for),
            pull_requests_ended: None,
        }
    }

    fn blue(text: &str) -> Option<StatusLine> {
        Some(StatusLine {
            tone: Tone::Working,
            text: text.to_string(),
        })
    }

    #[test]
    fn a_guess_shows_how_many_arms_work_meanwhile() {
        let live = session_with(vec![
            arm("writer-1", ArmState::Running, true),
            arm("writer-2", ArmState::Running, true),
            arm("reader-1", ArmState::Stopped, false),
        ]);
        let live = live.session(&api());
        let line = task_line(&waiting_for(WaitsFor::Guess), live, &name_of).unwrap();
        assert_eq!(line.text, "1 guess for you · 2 arms working");
        assert_eq!(line.tone, Tone::Working);
    }

    #[test]
    fn a_plan_that_waits_says_so_before_you_open_its_session() {
        let line = task_line(&waiting_for(WaitsFor::Plan), None, &name_of);
        assert_eq!(line, blue("Plan waiting for you"));
    }

    #[test]
    fn a_compare_says_who_works_now_once_you_open_its_session() {
        let summary = waiting_for(WaitsFor::Compare);
        assert_eq!(task_line(&summary, None, &name_of), blue("Compare ready"));
        let mut live = session_with(Vec::new());
        let mut info = live.session(&api()).unwrap().info().clone();
        info.task = Some(sample_task("compare-open"));
        live.apply_session(info);
        assert_eq!(
            task_line(&summary, live.session(&api()), &name_of),
            blue("Compare ready · Writer on web")
        );
    }

    #[test]
    fn a_loop_that_waits_says_what_for() {
        let summary = waiting_for(WaitsFor::Loop);
        let line = |live: Option<&LiveSession>| {
            let line = task_line(&summary, live, &name_of).unwrap();
            (line.tone, line.text)
        };
        let turn = (Tone::Asking, "Your turn in the loop".to_string());
        assert_eq!(line(None), turn);
        for (moment, tone, text) in [
            (LoopMoment::AtAGate, Tone::Asking, "Your turn in the loop"),
            (
                LoopMoment::SaidNoTooOften,
                Tone::Asking,
                "Loop stopped: Reviewer said no",
            ),
            (LoopMoment::ArmFailed, Tone::Failed, "Tester failed"),
            (LoopMoment::Crashed, Tone::Asking, "Loop stopped"),
        ] {
            let live = in_a_loop(moment, Vec::new());
            let line = line(live.session(&api()));
            assert_eq!(line, (tone, text.to_string()), "{moment:?}");
        }
    }

    #[test]
    fn a_loop_that_runs_says_who_is_on_which_step() {
        let text = |state: ArmState| {
            let live = in_a_loop(LoopMoment::Running, vec![arm("writer-1", state, true)]);
            loop_line(live.session(&api()).unwrap()).map(|line| line.text)
        };
        assert_eq!(
            text(ArmState::Running).as_deref(),
            Some("Writer · step 2 of 3")
        );
        assert_eq!(text(ArmState::Failed), None);
    }

    #[test]
    fn a_trace_waits_for_the_next_hop() {
        let mut live = session_with(Vec::new());
        let mut info = live.session(&api()).unwrap().info().clone();
        info.task = Some(sample_trace(&asks_after(&[])));
        live.apply_session(info);
        let line = task_line(&waiting_for(WaitsFor::Loop), live.session(&api()), &name_of);
        assert_eq!(line, blue("Next hop"));
    }

    #[test]
    fn a_failed_arm_has_no_line_of_a_task() {
        assert_eq!(
            task_line(&waiting_for(WaitsFor::Failed), None, &name_of),
            None
        );
    }

    #[test]
    fn a_failed_arm_comes_first_then_the_working_ones() {
        let live = session_with(vec![
            arm("writer", ArmState::Running, true),
            arm("reader", ArmState::Failed, false),
            arm("tester", ArmState::Running, true),
        ]);
        let expected = "reader failed · 2 arms working".to_string();
        assert_eq!(shown(&live), Some((Tone::Failed, expected)));
    }

    #[test]
    fn a_failed_arm_alone_says_only_that() {
        let live = session_with(vec![
            arm("reader", ArmState::Failed, false),
            arm("writer", ArmState::Stopped, false),
        ]);
        assert_eq!(
            shown(&live),
            Some((Tone::Failed, "reader failed".to_string()))
        );
    }

    #[test]
    fn an_arm_that_starts_again_is_starting() {
        let mut live = session_with(vec![
            arm("reader", ArmState::Failed, false),
            arm("writer", ArmState::Running, true),
        ]);
        assert!(live.start_again(&ArmId("reader".to_string())));
        let expected = "reader starting · 1 arm working".to_string();
        assert_eq!(shown(&live), Some((Tone::Working, expected)));
    }

    #[test]
    fn a_session_with_no_arm_at_work_has_no_line() {
        let live = session_with(vec![arm("writer", ArmState::Running, false)]);
        assert_eq!(shown(&live), None);
        let mut live = live;
        live.note(method::ARM_TURN_STARTED, Some(json!({"arm": "writer"})));
        let expected = "1 arm working".to_string();
        assert_eq!(shown(&live), Some((Tone::Working, expected)));
    }
}
