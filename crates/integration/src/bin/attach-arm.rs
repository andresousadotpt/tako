use std::env;
use std::ffi::OsString;
use std::io::{self, BufReader};
use std::path::PathBuf;
use std::process::ExitCode;

use tako::Cli;

fn main() -> ExitCode {
    let mut args = env::args_os().skip(1);
    let (Some(home), Some(session)) = (args.next(), args.next()) else {
        return ExitCode::from(2);
    };
    let mut cli = Cli {
        home: PathBuf::from(&home),
        current_folder: PathBuf::from(&home),
        logs_folder: None,
        launcher: None,
        input: &mut BufReader::new(io::stdin()),
        output: &mut io::stdout(),
        errors: &mut io::stderr(),
    };
    ExitCode::from(tako::run(&mut cli, vec![OsString::from("attach"), session]))
}
