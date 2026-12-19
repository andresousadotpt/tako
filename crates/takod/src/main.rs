use std::process::ExitCode;
use std::sync::Arc;

use tako_crash::Program;
use tako_platform::secrets::{self, SecretStore};
use tako_trace::Output;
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
    let config = Config::new(home).with_secrets(store);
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
