use tako_platform::sandbox::{Sandbox as Backend, SandboxState};

use crate::agents::profile::Sandbox;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BotSandbox {
    Tako,
    AgentOnly(String),
    Refused(String),
}

pub fn before_start(agent: &str, sandbox: Option<&Sandbox>, state: &SandboxState) -> BotSandbox {
    if sandbox.is_some_and(|sandbox| sandbox.bot.use_own) {
        return BotSandbox::AgentOnly(format!("{agent} runs bots in its own sandbox."));
    }
    match state {
        SandboxState::Ready => BotSandbox::Tako,
        SandboxState::Missing(reason) => without_tako(agent, sandbox, reason),
    }
}

pub fn after_early_exit(
    agent: &str,
    sandbox: Option<&Sandbox>,
    backend: &dyn Backend,
    stderr: &str,
) -> Option<BotSandbox> {
    backend
        .failed_to_start(stderr)
        .then(|| without_tako(agent, sandbox, stderr.trim()))
}

fn without_tako(agent: &str, sandbox: Option<&Sandbox>, reason: &str) -> BotSandbox {
    if sandbox.is_some_and(|sandbox| sandbox.on.is_some()) {
        BotSandbox::AgentOnly(reason.to_string())
    } else {
        BotSandbox::Refused(format!(
            "tako's sandbox isn't available, and {agent} has none of its own."
        ))
    }
}

#[cfg(test)]
mod tests {
    use tako_platform::sandbox::{Command, SandboxError, SandboxPolicy};

    use super::*;
    use crate::agents::profile::{BotNeeds, Delivery};

    #[derive(Debug)]
    struct FakeBackend;

    impl Backend for FakeBackend {
        fn check(&self) -> SandboxState {
            SandboxState::Ready
        }

        fn wrap(&self, command: Command, _: &SandboxPolicy) -> Result<Command, SandboxError> {
            Ok(command)
        }

        fn failed_to_start(&self, stderr: &str) -> bool {
            stderr.starts_with("sandbox-exec:")
        }
    }

    fn with_own_sandbox() -> Sandbox {
        Sandbox {
            on: Some(Delivery::default()),
            ..Sandbox::default()
        }
    }

    fn use_own() -> Sandbox {
        Sandbox {
            bot: BotNeeds {
                use_own: true,
                ..BotNeeds::default()
            },
            ..Sandbox::default()
        }
    }

    fn missing() -> SandboxState {
        SandboxState::Missing("sandbox-exec isn't there.".to_string())
    }

    #[test]
    fn a_ready_sandbox_runs_the_bot_in_takos() {
        let sandbox = with_own_sandbox();
        assert_eq!(
            before_start("claude-code", Some(&sandbox), &SandboxState::Ready),
            BotSandbox::Tako
        );
        assert_eq!(
            before_start("opencode", None, &SandboxState::Ready),
            BotSandbox::Tako
        );
    }

    #[test]
    fn use_own_always_runs_in_the_agents_sandbox() {
        let sandbox = use_own();
        for state in [SandboxState::Ready, missing()] {
            assert!(matches!(
                before_start("codex", Some(&sandbox), &state),
                BotSandbox::AgentOnly(_)
            ));
        }
    }

    #[test]
    fn a_missing_sandbox_falls_back_to_the_agents_own() {
        let sandbox = with_own_sandbox();
        assert_eq!(
            before_start("claude-code", Some(&sandbox), &missing()),
            BotSandbox::AgentOnly("sandbox-exec isn't there.".to_string())
        );
    }

    #[test]
    fn a_missing_sandbox_refuses_an_agent_with_none_of_its_own() {
        let refused = BotSandbox::Refused(
            "tako's sandbox isn't available, and opencode has none of its own.".to_string(),
        );
        assert_eq!(before_start("opencode", None, &missing()), refused);
        let no_on = Sandbox::default();
        assert_eq!(before_start("opencode", Some(&no_on), &missing()), refused);
    }

    #[test]
    fn a_sandbox_start_failure_falls_back() {
        let sandbox = with_own_sandbox();
        let stderr = "sandbox-exec: sandbox_apply: Operation not permitted\n";
        assert_eq!(
            after_early_exit("claude-code", Some(&sandbox), &FakeBackend, stderr),
            Some(BotSandbox::AgentOnly(
                "sandbox-exec: sandbox_apply: Operation not permitted".to_string()
            ))
        );
    }

    #[test]
    fn a_sandbox_start_failure_refuses_an_agent_with_none_of_its_own() {
        let stderr = "sandbox-exec: sandbox_apply: Operation not permitted";
        assert!(matches!(
            after_early_exit("opencode", None, &FakeBackend, stderr),
            Some(BotSandbox::Refused(_))
        ));
    }

    #[test]
    fn any_other_early_exit_fails_the_run() {
        let sandbox = with_own_sandbox();
        let stderr = "Error: Cannot find module 'x'";
        assert_eq!(
            after_early_exit("claude-code", Some(&sandbox), &FakeBackend, stderr),
            None
        );
    }
}
