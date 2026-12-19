use std::process::ExitCode;

use takod::{Config, ServeError};

fn main() -> ExitCode {
    let Some(home) = tako_protocol::home::tako_home() else {
        eprintln!("takod: can't find your home folder. Set HOME or TAKO_HOME.");
        return ExitCode::FAILURE;
    };
    match takod::run(Config::new(home)) {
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
