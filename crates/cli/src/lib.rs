mod args;
mod attach;
mod bot;
mod check;
mod connect;
mod failure;
mod interrupts;
mod mcp_relay;
mod open;
mod restart;
mod system;
mod version;

use std::ffi::OsString;
use std::io::{BufRead, Write};
use std::path::PathBuf;

use tako_protocol::Launcher;

pub use args::{Command, USAGE, parse};
pub use attach::notice as attach_notice;
pub use failure::{EXIT_FAILED, EXIT_MISMATCH, EXIT_OK, Failure};
pub use open::NO_APP;
pub use restart::{END_TERMINALS, NOTHING_STOPPED, quit_when_idle, restart_note};
pub use system::run_on_this_system;

pub struct Cli<'a> {
    pub home: PathBuf,
    pub current_folder: PathBuf,
    pub logs_folder: Option<PathBuf>,
    pub launcher: Option<&'a dyn Launcher>,
    pub input: &'a mut dyn BufRead,
    pub output: &'a mut dyn Write,
    pub errors: &'a mut dyn Write,
}

pub fn run(cli: &mut Cli, args: Vec<OsString>) -> u8 {
    match args::parse(args).and_then(|command| run_command(cli, command)) {
        Ok(()) => EXIT_OK,
        Err(failure) => {
            let _ = writeln!(cli.errors, "{}", failure.message);
            failure.code
        }
    }
}

fn run_command(cli: &mut Cli, command: Command) -> Result<(), Failure> {
    match command {
        Command::Open(folders) => open::open(cli, folders),
        Command::Attach { session, arm } => attach::attach(cli, session, arm),
        Command::BotList => bot::list(cli),
        Command::BotRun(name) => bot::run::run(cli, &name),
        Command::BotAnswer { name, answer } => bot::run::answer(cli, &name, &answer),
        Command::BotStop(name) => bot::run::stop(cli, &name),
        Command::BotWebhook { name, secret } => bot::webhook::show(cli, &name, secret),
        Command::Check(folders) => check::check(cli, folders),
        Command::Restart => restart::restart(cli),
        Command::McpRelay { mode, url } => mcp_relay::run_on_stdio(mode, &url),
        Command::Version => version::print_versions(cli),
        Command::Help => Ok(writeln!(cli.output, "{USAGE}")?),
    }
}
