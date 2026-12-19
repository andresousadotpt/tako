use std::env;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use tako_crash::Program;
use tako_platform::secrets::{self, SecretStore};
use tako_protocol::home::HOME_VARIABLE;
use tako_trace::Output;
use takod::agents::env::AgentEnvSetup;
use takod::{Config, ServeError};

fn main() -> ExitCode {
    let _trace = tako_trace::init("takod", Output::LogsFolder);
    tako_crash::install(Program::Takod);
    tako_crash::panic_if_asked();
    let Some(home) = tako_protocol::home::tako_home() else {
        tracing::error!("can't find your home folder. Set HOME or TAKO_HOME.");
        return ExitCode::FAILURE;
    };
    let store = secrets::platform_store();
    tako_crash::redact_values_from(secret_values(Arc::clone(&store)));
    let mut config = with_user_cache(Config::new(home)).with_secrets(store);
    config.agent_env = agent_env_setup();
    match takod::run(config) {
        Ok(reason) => {
            tracing::info!(?reason, "stopped");
            ExitCode::SUCCESS
        }
        Err(ServeError::AlreadyRunning) => {
            tracing::info!("{}", ServeError::AlreadyRunning);
            ExitCode::SUCCESS
        }
        Err(error) => {
            tracing::error!(%error, "can't run");
            ExitCode::FAILURE
        }
    }
}

fn secret_values(store: Arc<dyn SecretStore>) -> impl Fn() -> Vec<String> + Send + Sync {
    move || secrets::values(store.as_ref()).unwrap_or_default()
}

fn agent_env_setup() -> AgentEnvSetup {
    AgentEnvSetup {
        shell: env::var_os("SHELL").map(PathBuf::from),
        launch_path: env::var_os("PATH").unwrap_or_default(),
        user_home: env::home_dir(),
    }
}

fn with_user_cache(config: Config) -> Config {
    let tako_home_is_set = env::var_os(HOME_VARIABLE).is_some_and(|folder| !folder.is_empty());
    match env::home_dir() {
        Some(user_home) if !tako_home_is_set => config.with_cache(user_cache(&user_home)),
        _ => config,
    }
}

#[cfg(target_os = "macos")]
fn user_cache(user_home: &std::path::Path) -> PathBuf {
    takod::mac_cache_folder(user_home)
}

#[cfg(not(target_os = "macos"))]
fn user_cache(user_home: &std::path::Path) -> PathBuf {
    takod::xdg_cache_folder(user_home, env::var_os("XDG_CACHE_HOME"))
}
