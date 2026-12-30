use tako_platform::sandbox::{Command, Sandbox, SandboxError, SandboxPolicy, SandboxState};

#[derive(Debug)]
pub struct RunsDirectly;

impl Sandbox for RunsDirectly {
    fn check(&self) -> SandboxState {
        SandboxState::Ready
    }

    fn wrap(&self, command: Command, _: &SandboxPolicy) -> Result<Command, SandboxError> {
        Ok(command)
    }

    fn failed_to_start(&self, _: &str) -> bool {
        false
    }
}
