use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};

use crate::Cli;
use crate::connect::{connect, say_hello};
use crate::failure::Failure;

pub const NO_APP: &str = "No tako app is open. The session shows when you open tako.";

pub fn open(cli: &mut Cli, folders: Vec<OsString>) -> Result<(), Failure> {
    let folders = absolute_folders(&cli.current_folder, &folders)?;
    let client = connect(cli)?;
    say_hello(&client)?;
    let opened = client.open_session(folders)?;
    if opened.shown {
        Ok(())
    } else {
        show_in_app(cli)
    }
}

pub fn absolute_folders(
    current_folder: &Path,
    folders: &[OsString],
) -> Result<Vec<PathBuf>, Failure> {
    folders
        .iter()
        .map(|folder| absolute_folder(current_folder, folder))
        .collect()
}

fn absolute_folder(current_folder: &Path, folder: &OsStr) -> Result<PathBuf, Failure> {
    fs::canonicalize(current_folder.join(folder))
        .map_err(|_| Failure::new(format!("No folder at {}.", folder.display())))
}

fn show_in_app(cli: &mut Cli) -> Result<(), Failure> {
    let Some(launcher) = cli.launcher else {
        writeln!(cli.output, "{NO_APP}")?;
        return Ok(());
    };
    launcher.open_app().map_err(|error| {
        Failure::new(format!(
            "No tako app is open, and tako can't open it: {error}. The session shows when you open tako."
        ))
    })
}
