use std::env;
use std::io;
use std::path::PathBuf;
use std::process::ExitCode;

use tako_testkit::fake_language_server::run;

fn main() -> ExitCode {
    let mut args = env::args().skip(1);
    let Some(folder) = args.next().map(PathBuf::from) else {
        eprintln!("Usage: fake-language-server <folder> [arguments]");
        return ExitCode::from(2);
    };
    let args: Vec<String> = args.collect();
    match run(&folder, &args, io::stdin().lock(), io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("fake-language-server: {error}");
            ExitCode::FAILURE
        }
    }
}
