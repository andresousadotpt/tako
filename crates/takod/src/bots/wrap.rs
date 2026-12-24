use agent_client_protocol::v1::schema::{EnvVariable, McpServerStdio};
use tako_platform::sandbox::{Command, Sandbox as Backend, SandboxError, SandboxPolicy};

use super::fallback::BotSandbox;
use crate::agents::delivery;
use crate::agents::profile::{Delivery, Sandbox};
use crate::agents::start::StartPlan;

pub fn fit(
    choice: &BotSandbox,
    plan: StartPlan,
    sandbox: Option<&Sandbox>,
    backend: &dyn Backend,
    policy: &SandboxPolicy,
) -> Result<StartPlan, String> {
    match choice {
        BotSandbox::Tako => {
            let off = sandbox.and_then(|sandbox| sandbox.off.as_ref());
            in_takos_sandbox(backend, with_delivery(plan, off), policy)
                .map_err(|error| error.to_string())
        }
        BotSandbox::AgentOnly(_) => {
            let on = sandbox.and_then(|sandbox| sandbox.on.as_ref());
            Ok(with_policy_env(with_delivery(plan, on), policy))
        }
        BotSandbox::Refused(reason) => Err(reason.clone()),
    }
}

pub fn mcp_server(
    backend: &dyn Backend,
    mut server: McpServerStdio,
    policy: &SandboxPolicy,
) -> Result<McpServerStdio, SandboxError> {
    let command = Command {
        program: server.command.clone(),
        args: server.args.clone(),
        env: Vec::new(),
    };
    let wrapped = backend.wrap(command, policy)?;
    server.command = wrapped.program;
    server.args = wrapped.args;
    server.env.extend(
        wrapped
            .env
            .into_iter()
            .map(|(name, value)| EnvVariable::new(name, value.to_string_lossy())),
    );
    Ok(server)
}

fn in_takos_sandbox(
    backend: &dyn Backend,
    plan: StartPlan,
    policy: &SandboxPolicy,
) -> Result<StartPlan, SandboxError> {
    let StartPlan {
        program,
        args,
        env,
        meta,
    } = plan;
    let wrapped = backend.wrap(Command { program, args, env }, policy)?;
    Ok(StartPlan {
        program: wrapped.program,
        args: wrapped.args,
        env: wrapped.env,
        meta,
    })
}

fn with_policy_env(mut plan: StartPlan, policy: &SandboxPolicy) -> StartPlan {
    plan.env.extend(
        policy
            .env
            .iter()
            .map(|(name, value)| (name.clone(), value.into())),
    );
    plan
}

fn with_delivery(plan: StartPlan, delivery: Option<&Delivery>) -> StartPlan {
    match delivery {
        Some(delivery) => delivery::apply(plan, delivery),
        None => plan,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::ffi::OsString;
    use std::path::PathBuf;

    use serde_json::{Map, Value, json};
    use tako_platform::sandbox::SandboxState;

    use super::*;

    const SANDBOX_EXEC: &str = "/usr/bin/sandbox-exec";

    #[derive(Debug)]
    struct FakeBackend;

    impl Backend for FakeBackend {
        fn check(&self) -> SandboxState {
            SandboxState::Ready
        }

        fn wrap(&self, command: Command, policy: &SandboxPolicy) -> Result<Command, SandboxError> {
            let mut args = vec![command.program.display().to_string()];
            args.extend(command.args);
            let mut env = command.env;
            env.extend(
                policy
                    .env
                    .iter()
                    .map(|(name, value)| (name.clone(), OsString::from(value))),
            );
            Ok(Command {
                program: PathBuf::from(SANDBOX_EXEC),
                args,
                env,
            })
        }

        fn failed_to_start(&self, _: &str) -> bool {
            false
        }
    }

    fn plan() -> StartPlan {
        StartPlan {
            program: PathBuf::from("/usr/local/bin/node"),
            args: vec!["/a/index.js".to_string()],
            env: vec![("PATH".to_string(), OsString::from("/usr/bin"))],
            meta: Map::new(),
        }
    }

    fn meta(enabled: bool) -> Delivery {
        let mut meta = Map::new();
        meta.insert("agent.sandbox".to_string(), json!({ "enabled": enabled }));
        Delivery {
            meta,
            ..Delivery::default()
        }
    }

    fn sandbox() -> Sandbox {
        Sandbox {
            on: Some(meta(true)),
            off: Some(meta(false)),
            ..Sandbox::default()
        }
    }

    fn policy() -> SandboxPolicy {
        SandboxPolicy {
            env: vec![("TMPDIR".to_string(), "/t/tmp".to_string())],
            ..SandboxPolicy::default()
        }
    }

    #[test]
    fn takos_sandbox_wraps_the_agent_and_turns_its_own_off() {
        let fitted = fit(
            &BotSandbox::Tako,
            plan(),
            Some(&sandbox()),
            &FakeBackend,
            &policy(),
        )
        .unwrap();
        assert_eq!(fitted.program, PathBuf::from(SANDBOX_EXEC));
        assert_eq!(fitted.args, ["/usr/local/bin/node", "/a/index.js"]);
        assert_eq!(
            Value::Object(fitted.meta),
            json!({ "agent": { "sandbox": { "enabled": false } } })
        );
        assert_eq!(fitted.env[1].0, "TMPDIR");
    }

    #[test]
    fn agent_sandbox_only_turns_its_own_on_with_no_wrap() {
        let choice = BotSandbox::AgentOnly("sandbox-exec isn't there.".to_string());
        let fitted = fit(&choice, plan(), Some(&sandbox()), &FakeBackend, &policy()).unwrap();
        assert_eq!(fitted.program, PathBuf::from("/usr/local/bin/node"));
        assert_eq!(
            Value::Object(fitted.meta),
            json!({ "agent": { "sandbox": { "enabled": true } } })
        );
        assert_eq!(
            fitted.env[1],
            ("TMPDIR".to_string(), OsString::from("/t/tmp"))
        );
    }

    #[test]
    fn a_refused_bot_doesnt_start() {
        let choice = BotSandbox::Refused("no sandbox".to_string());
        assert_eq!(
            fit(&choice, plan(), None, &FakeBackend, &policy()),
            Err("no sandbox".to_string())
        );
    }

    #[test]
    fn a_stdio_server_runs_inside_sandbox_exec() {
        let server = McpServerStdio::new("postgres", "/usr/local/bin/postgres-mcp")
            .args(vec!["--read-only".to_string()])
            .env(vec![EnvVariable::new("DB", "api")]);
        let wrapped = mcp_server(&FakeBackend, server, &policy()).unwrap();
        assert_eq!(wrapped.name, "postgres");
        assert_eq!(wrapped.command, PathBuf::from(SANDBOX_EXEC));
        assert_eq!(wrapped.args, ["/usr/local/bin/postgres-mcp", "--read-only"]);
        let env: BTreeMap<String, String> = wrapped
            .env
            .into_iter()
            .map(|variable| (variable.name, variable.value))
            .collect();
        assert_eq!(env["DB"], "api");
        assert_eq!(env["TMPDIR"], "/t/tmp");
    }
}
