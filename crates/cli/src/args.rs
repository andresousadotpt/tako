use std::ffi::OsString;

use crate::failure::Failure;

pub const USAGE: &str = "\
Usage:
  tako [folder]...   Open a session in these folders, or in this folder
  tako attach <session>
                     Open an arm of this session in its agent's CLI
  tako check [folder]...
                     Check your tako files, and those of these folders
  tako restart       Restart takod
  tako --version     Print the versions of tako, takod, and the protocol
  tako --help        Print this help

To open a folder named attach, check, or restart, write ./attach, ./check,
or ./restart.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Open(Vec<OsString>),
    Attach(OsString),
    Check(Vec<OsString>),
    Restart,
    Version,
    Help,
}

pub fn parse(args: Vec<OsString>) -> Result<Command, Failure> {
    let Some(first) = args.first().and_then(|arg| arg.to_str()) else {
        return open(args);
    };
    match first {
        "attach" => attach(&args),
        "check" => check(&args),
        "restart" => alone(Command::Restart, &args),
        "--version" | "-V" => alone(Command::Version, &args),
        "--help" | "-h" => alone(Command::Help, &args),
        _ => open(args),
    }
}

fn alone(command: Command, args: &[OsString]) -> Result<Command, Failure> {
    match args {
        [_] => Ok(command),
        _ => Err(usage_failure("takes no other arguments", &args[0])),
    }
}

fn attach(args: &[OsString]) -> Result<Command, Failure> {
    match args {
        [_, session] if !is_option(session) => Ok(Command::Attach(session.clone())),
        _ => Err(usage_failure("takes one session name", &args[0])),
    }
}

fn check(args: &[OsString]) -> Result<Command, Failure> {
    let folders = &args[1..];
    if let Some(option) = folders.iter().find(|arg| is_option(arg)) {
        return Err(usage_failure("is not an option of tako check", option));
    }
    match folders {
        [] => Ok(Command::Check(vec![OsString::from(".")])),
        _ => Ok(Command::Check(folders.to_vec())),
    }
}

fn open(args: Vec<OsString>) -> Result<Command, Failure> {
    if let Some(option) = args.iter().find(|arg| is_option(arg)) {
        return Err(usage_failure("is not an option of tako", option));
    }
    if args.is_empty() {
        return Ok(Command::Open(vec![OsString::from(".")]));
    }
    Ok(Command::Open(args))
}

fn is_option(arg: &OsString) -> bool {
    arg.to_str().is_some_and(|text| text.starts_with('-'))
}

fn usage_failure(problem: &str, arg: &OsString) -> Failure {
    Failure::new(format!("{} {problem}.\n\n{USAGE}", arg.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_words(words: &[&str]) -> Result<Command, Failure> {
        parse(words.iter().map(OsString::from).collect())
    }

    fn folders(words: &[&str]) -> Command {
        Command::Open(words.iter().map(OsString::from).collect())
    }

    #[test]
    fn no_arguments_open_this_folder() {
        assert_eq!(parse_words(&[]).unwrap(), folders(&["."]));
    }

    #[test]
    fn folders_open_one_session() {
        assert_eq!(
            parse_words(&["~/repos/api", "web"]).unwrap(),
            folders(&["~/repos/api", "web"])
        );
    }

    #[test]
    fn each_command_has_its_word() {
        assert_eq!(parse_words(&["restart"]).unwrap(), Command::Restart);
        assert_eq!(parse_words(&["--version"]).unwrap(), Command::Version);
        assert_eq!(parse_words(&["-V"]).unwrap(), Command::Version);
        assert_eq!(parse_words(&["--help"]).unwrap(), Command::Help);
        assert_eq!(parse_words(&["-h"]).unwrap(), Command::Help);
    }

    #[test]
    fn attach_takes_one_session() {
        assert_eq!(
            parse_words(&["attach", "api-2"]).unwrap(),
            Command::Attach(OsString::from("api-2"))
        );
    }

    #[test]
    fn attach_needs_a_session() {
        let failure = parse_words(&["attach"]).unwrap_err();
        assert!(
            failure
                .message
                .starts_with("attach takes one session name.")
        );
    }

    #[test]
    fn check_takes_folders_or_this_folder() {
        assert_eq!(
            parse_words(&["check"]).unwrap(),
            Command::Check(vec![OsString::from(".")])
        );
        assert_eq!(
            parse_words(&["check", "api", "web"]).unwrap(),
            Command::Check(vec![OsString::from("api"), OsString::from("web")])
        );
        let failure = parse_words(&["check", "--all"]).unwrap_err();
        assert!(
            failure
                .message
                .starts_with("--all is not an option of tako check.")
        );
    }

    #[test]
    fn a_folder_named_restart_needs_a_path() {
        assert_eq!(
            parse_words(&["./restart"]).unwrap(),
            folders(&["./restart"])
        );
    }

    #[test]
    fn a_command_takes_no_other_arguments() {
        let failure = parse_words(&["restart", "now"]).unwrap_err();
        assert!(
            failure
                .message
                .starts_with("restart takes no other arguments.")
        );
    }

    #[test]
    fn an_unknown_option_shows_the_usage() {
        let failure = parse_words(&["api", "--force"]).unwrap_err();
        assert!(
            failure
                .message
                .starts_with("--force is not an option of tako.")
        );
        assert!(failure.message.ends_with(USAGE));
    }
}
