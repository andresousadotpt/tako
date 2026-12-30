use std::collections::BTreeMap;

use tako_app::terminal::{ListedTerminal, TerminalKey};
use tako_protocol::agent::{Agent, AgentCli, shown_name};
use tako_protocol::arm::ArmId;
use tako_protocol::repo_or_folder::RepoOrFolder;
use tako_protocol::session::{ArmState, SessionArm};
use tako_protocol::storage::RepoId;
use tako_protocol::trust::RepoTrust;

use super::labels;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Standing {
    CanOpen,
    InTheTerminalTab(TerminalKey),
    CantOpen(WhyNot),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WhyNot {
    NoCli,
    Works,
    InAnotherTerminal,
    NotOnPath { command: String },
    PromptWaits,
    NotPrompted,
    NotTrusted(RepoTrust),
}

#[derive(Debug, Default)]
pub struct Untrusted {
    repos: BTreeMap<RepoId, RepoTrust>,
    worktrees: BTreeMap<ArmId, RepoTrust>,
}

pub struct Known<'a> {
    pub agents: &'a [Agent],
    pub terminals: &'a [ListedTerminal],
    pub untrusted: &'a Untrusted,
}

pub enum AgentsCli<'a> {
    Unknown,
    None,
    Known(&'a AgentCli),
}

impl Untrusted {
    pub fn note(&mut self, report: RepoTrust) {
        match (report.arm.clone(), report.repo.clone()) {
            (Some(arm), _) if report.state.needs_an_answer() => {
                self.worktrees.insert(arm, report);
            }
            (Some(arm), _) => {
                self.worktrees.remove(&arm);
            }
            (None, Some(repo)) if report.state.needs_an_answer() => {
                self.repos.insert(repo, report);
            }
            (None, _) => self.repos.retain(|_, known| known.folder != report.folder),
        }
    }

    pub fn note_refusal(&mut self, arm: &SessionArm, report: RepoTrust) {
        if report.arm.is_some() {
            self.worktrees.insert(arm.arm.clone(), report);
        } else {
            self.repos.insert(arm.repo.clone(), report);
        }
    }

    fn of(&self, arm: &SessionArm) -> Option<&RepoTrust> {
        self.repos
            .get(&arm.repo)
            .or_else(|| self.worktrees.get(&arm.arm))
    }
}

impl Known<'_> {
    pub fn standing(&self, arm: &SessionArm) -> Standing {
        if arm.state == ArmState::Attached {
            return terminal_of(&arm.arm, self.terminals)
                .map_or(Standing::CantOpen(WhyNot::InAnotherTerminal), |listed| {
                    Standing::InTheTerminalTab(listed.key.clone())
                });
        }
        self.why_not(arm)
            .map_or(Standing::CanOpen, Standing::CantOpen)
    }

    fn why_not(&self, arm: &SessionArm) -> Option<WhyNot> {
        let cli = cli_of(arm, self.agents);
        if matches!(cli, AgentsCli::None) {
            return Some(WhyNot::NoCli);
        }
        if arm.in_turn {
            return Some(WhyNot::Works);
        }
        if let AgentsCli::Known(cli) = cli
            && !cli.on_path
        {
            let command = cli.command.clone();
            return Some(WhyNot::NotOnPath { command });
        }
        if arm.prompt_waits {
            return Some(WhyNot::PromptWaits);
        }
        if !arm.has_agent_session {
            return Some(WhyNot::NotPrompted);
        }
        let report = self.untrusted.of(arm)?;
        Some(WhyNot::NotTrusted(report.clone()))
    }
}

impl Standing {
    pub fn detail(&self, arm: &SessionArm, agents: &[Agent]) -> String {
        let detail = match self {
            Standing::CanOpen => shown_name(agents, &arm.agent),
            Standing::InTheTerminalTab(_) => labels::IN_THE_TERMINAL_TAB,
            Standing::CantOpen(why) => why.detail(),
        };
        detail.to_string()
    }
}

impl WhyNot {
    fn detail(&self) -> &'static str {
        match self {
            WhyNot::NoCli => labels::HAS_NO_CLI,
            WhyNot::Works => labels::WORKS_NOW,
            WhyNot::InAnotherTerminal => labels::IN_ANOTHER_TERMINAL,
            WhyNot::NotOnPath { .. } => labels::NOT_ON_YOUR_PATH,
            WhyNot::PromptWaits => labels::A_PROMPT_WAITS,
            WhyNot::NotPrompted => labels::NOT_PROMPTED_YET,
            WhyNot::NotTrusted(_) => labels::NOT_TRUSTED,
        }
    }

    pub fn reason(&self, arm: &SessionArm, agents: &[Agent]) -> String {
        match self {
            WhyNot::NoCli => labels::AGENT_HAS_NO_CLI.to_string(),
            WhyNot::Works => labels::works_now(&arm.arm),
            WhyNot::InAnotherTerminal => labels::open_in_another_terminal(&arm.arm),
            WhyNot::NotOnPath { command } => {
                labels::isnt_on_your_path(command, shown_name(agents, &arm.agent))
            }
            WhyNot::PromptWaits => labels::a_prompt_waits_for(&arm.arm),
            WhyNot::NotPrompted => labels::has_no_agent_session(&arm.arm),
            WhyNot::NotTrusted(report) => match &report.arm {
                Some(arm) => labels::worktree_isnt_trusted(arm),
                None => {
                    let own = RepoOrFolder::of(report.repo.as_ref());
                    labels::isnt_trusted(&report.folder, own)
                }
            },
        }
    }
}

pub fn cli_of<'a>(arm: &SessionArm, agents: &'a [Agent]) -> AgentsCli<'a> {
    match agents.iter().find(|agent| agent.name == arm.agent) {
        Some(agent) => agent
            .attach
            .as_ref()
            .map_or(AgentsCli::None, AgentsCli::Known),
        None => AgentsCli::Unknown,
    }
}

pub fn terminal_of<'a>(arm: &ArmId, terminals: &'a [ListedTerminal]) -> Option<&'a ListedTerminal> {
    terminals
        .iter()
        .find(|listed| listed.runs() && listed.terminal.arm.as_ref() == Some(arm))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use tako_protocol::agent::{AgentSource, AgentState};
    use tako_protocol::terminal::{Terminal, TerminalExit};
    use tako_protocol::trust::{ArmConfig, TrustState};
    use tako_protocol::types::{SessionId, TerminalId};

    use super::*;

    fn repo() -> RepoId {
        RepoId("github.com/acme/api".to_string())
    }

    fn arm() -> SessionArm {
        SessionArm {
            arm: ArmId("writer".to_string()),
            agent: "claude-code".to_string(),
            repo: repo(),
            worktree: Some(PathBuf::from("/w/api")),
            branch: Some("tako/api/writer".to_string()),
            your_folder: None,
            state: ArmState::Running,
            mode: None,
            model: None,
            paused: None,
            in_turn: false,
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

    fn agents(cli: Option<bool>) -> Vec<Agent> {
        vec![Agent {
            name: "claude-code".to_string(),
            shown_name: "Claude Code".to_string(),
            source: AgentSource::Shipped,
            state: AgentState::Ready,
            reason: None,
            version: None,
            modes: Vec::new(),
            models: Vec::new(),
            model_names: BTreeMap::new(),
            grayed_out_models: Vec::new(),
            efforts: Vec::new(),
            attach: cli.map(|on_path| AgentCli {
                command: "claude".to_string(),
                on_path,
                note: None,
            }),
            hides_tools: Vec::new(),
            has_sandbox: false,
            details: None,
            copy: None,
            update: None,
            is_signed_out: false,
            can_sign_in: false,
            copy_bytes: None,
        }]
    }

    fn terminal(arm: Option<&str>, exit: Option<TerminalExit>) -> ListedTerminal {
        let terminal = TerminalId("1".to_string());
        ListedTerminal {
            key: TerminalKey {
                takod_run: 0,
                terminal: terminal.clone(),
            },
            terminal: Terminal {
                terminal,
                session: SessionId("api".to_string()),
                folder: PathBuf::from("/w/api"),
                arm: arm.map(|arm| ArmId(arm.to_string())),
                title: "Claude Code".to_string(),
                program: None,
                exit,
            },
            is_gone: false,
        }
    }

    fn report() -> RepoTrust {
        RepoTrust {
            folder: PathBuf::from("/Users/example/repos/api"),
            repo: Some(repo()),
            state: TrustState::Untrusted,
            digest: String::new(),
            items: Vec::new(),
            changes: Vec::new(),
            arm: None,
        }
    }

    fn untrusted() -> Untrusted {
        let mut untrusted = Untrusted::default();
        untrusted.note(report());
        untrusted
    }

    fn detail(arm: &SessionArm, agents: &[Agent], known_untrusted: bool) -> String {
        let known = Known {
            agents,
            terminals: &[],
            untrusted: &if known_untrusted {
                untrusted()
            } else {
                Untrusted::default()
            },
        };
        known.standing(arm).detail(arm, agents)
    }

    #[test]
    fn an_arm_that_can_open_shows_its_agent() {
        assert_eq!(detail(&arm(), &agents(Some(true)), false), "Claude Code");
    }

    #[test]
    fn an_arm_can_open_until_the_agents_are_known() {
        assert_eq!(detail(&arm(), &[], false), "claude-code");
    }

    #[test]
    fn an_arm_that_cant_open_says_why() {
        let ready = agents(Some(true));
        let works = SessionArm {
            in_turn: true,
            waits_for: None,
            waits_for_fetch: false,
            ..arm()
        };
        let waits = SessionArm {
            prompt_waits: true,
            ..arm()
        };
        let new = SessionArm {
            has_agent_session: false,
            ..arm()
        };
        assert_eq!(detail(&arm(), &agents(None), true), "Its agent has no CLI");
        assert_eq!(detail(&works, &agents(Some(false)), true), "Works now");
        assert_eq!(
            detail(&arm(), &agents(Some(false)), true),
            "Not on your PATH"
        );
        assert_eq!(detail(&waits, &ready, true), "A prompt waits");
        assert_eq!(detail(&new, &ready, true), "Not prompted yet");
        assert_eq!(detail(&arm(), &ready, true), "Not trusted");
    }

    #[test]
    fn a_changed_worktree_shows_after_its_repo_is_trusted() {
        let in_worktree = RepoTrust {
            state: TrustState::Changed,
            arm: Some(arm().arm),
            ..report()
        };
        let mut untrusted = untrusted();
        untrusted.note(in_worktree.clone());
        let trusted = |report: RepoTrust| RepoTrust {
            state: TrustState::Trusted,
            ..report
        };
        assert_eq!(untrusted.of(&arm()), Some(&report()));
        untrusted.note(trusted(report()));
        assert_eq!(untrusted.of(&arm()), Some(&in_worktree));
        let other = SessionArm {
            arm: ArmId("reader".to_string()),
            ..arm()
        };
        assert_eq!(untrusted.of(&other), None);
        assert_eq!(
            WhyNot::NotTrusted(in_worktree.clone()).reason(&arm(), &[]),
            "The config in writer's worktree isn't what you trusted. It can run commands in the CLI, so review it first."
        );
        untrusted.note(trusted(in_worktree));
        assert_eq!(untrusted.of(&arm()), None);
    }

    #[test]
    fn an_open_arm_shows_where_its_cli_runs() {
        let attached = SessionArm {
            state: ArmState::Attached,
            ..arm()
        };
        let standing_with = |terminals: &[ListedTerminal]| {
            Known {
                agents: &agents(Some(true)),
                terminals,
                untrusted: &Untrusted::default(),
            }
            .standing(&attached)
        };
        let elsewhere = Standing::CantOpen(WhyNot::InAnotherTerminal);
        let in_the_tab = terminal(Some("writer"), None);
        assert_eq!(
            standing_with(std::slice::from_ref(&in_the_tab)),
            Standing::InTheTerminalTab(in_the_tab.key)
        );
        assert_eq!(standing_with(&[]), elsewhere);
        assert_eq!(standing_with(&[terminal(None, None)]), elsewhere);
        let ended = terminal(Some("writer"), Some(TerminalExit::Code(1)));
        assert_eq!(standing_with(&[ended]), elsewhere);
    }
}
