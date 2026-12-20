use std::env;
use std::process::ExitCode;

fn main() -> ExitCode {
    ExitCode::from(tako::run_on_this_system(env::args_os().skip(1).collect()))
}
