use std::env;
use std::process::ExitCode;

use tako_crash::Program;
use tako_trace::Output;

fn main() -> ExitCode {
    let _trace = tako_trace::init("tako", Output::Stderr);
    tako_crash::install(Program::Cli);
    tako_crash::panic_if_asked();
    ExitCode::from(tako::run_on_this_system(env::args_os().skip(1).collect()))
}
