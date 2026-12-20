use std::env;
use std::ffi::OsString;
use std::io::{self, BufReader};
use std::path::PathBuf;

use tako_protocol::Launcher;
use tako_protocol::home::{self, HOME_VARIABLE};

use crate::failure::EXIT_FAILED;
use crate::{Cli, run};

pub fn run_on_this_system(args: Vec<OsString>) -> u8 {
    let (home, current_folder) = match home_and_current_folder() {
        Ok(folders) => folders,
        Err(message) => {
            eprintln!("{message}");
            return EXIT_FAILED;
        }
    };
    let mut input = BufReader::new(io::stdin());
    let mut cli = Cli {
        home,
        current_folder,
        logs_folder: tako_trace::logs_folder(),
        launcher: launcher(tako_home_is_set()),
        input: &mut input,
        output: &mut io::stdout(),
        errors: &mut io::stderr(),
    };
    run(&mut cli, args)
}

fn home_and_current_folder() -> Result<(PathBuf, PathBuf), String> {
    let home = home::tako_home().ok_or("Can't find your home folder. Set HOME or TAKO_HOME.")?;
    let current_folder =
        env::current_dir().map_err(|error| format!("Can't read the current folder: {error}."))?;
    Ok((home, current_folder))
}

fn tako_home_is_set() -> bool {
    env::var_os(HOME_VARIABLE).is_some_and(|folder| !folder.is_empty())
}

#[cfg(target_os = "macos")]
fn launcher(tako_home_is_set: bool) -> Option<&'static dyn Launcher> {
    if tako_home_is_set {
        None
    } else {
        Some(&tako_platform::launch_agent::Launchd)
    }
}

#[cfg(not(target_os = "macos"))]
fn launcher(_tako_home_is_set: bool) -> Option<&'static dyn Launcher> {
    None
}
