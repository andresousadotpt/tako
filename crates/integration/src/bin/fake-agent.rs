use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

use agent_client_protocol::Stdio;
use tako_testkit::fake_agent::{Script, serve};

fn main() -> ExitCode {
    let Some(path) = env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("Usage: fake-agent <script.yaml>");
        return ExitCode::from(2);
    };
    let script = match Script::load(&path) {
        Ok(script) => script,
        Err(error) => return fail(&error.to_string()),
    };
    match futures::executor::block_on(serve(script, Stdio::new())) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => fail(&error.message),
    }
}

fn fail(message: &str) -> ExitCode {
    eprintln!("fake-agent: {message}");
    ExitCode::FAILURE
}
