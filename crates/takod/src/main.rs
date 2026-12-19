use std::process::ExitCode;

use takod::{Config, ServeError};

fn main() -> ExitCode {
    let Some(home) = tako_protocol::home::tako_home() else {
        eprintln!("takod: can't find your home folder. Set HOME or TAKO_HOME.");
        return ExitCode::FAILURE;
    };
    let config = Config::new(home).with_secrets(tako_platform::secrets::platform_store());
    match takod::run(config) {
        Ok(reason) => {
            eprintln!("takod: stopped ({reason:?})");
            ExitCode::SUCCESS
        }
        Err(ServeError::AlreadyRunning) => {
            eprintln!("takod: {}", ServeError::AlreadyRunning);
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("takod: {error}");
            ExitCode::FAILURE
        }
    }
}
