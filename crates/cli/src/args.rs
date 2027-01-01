use std::ffi::OsString;

use tako_protocol::mcp_server::{RELAY_ARGS, RELAY_HTTP_FLAG};

use crate::bot::webhook::Secret;
use crate::failure::Failure;
use crate::mcp_relay::Mode;

pub const USAGE: &str = "\
Usage:
  tako [folder]...   Open a session in these folders, or in this folder
  tako --no-folder   Open a session with no folder, just to ask or learn
  tako attach <session> [arm]
                     Open an arm of this session in its agent's CLI
  tako bot list      List your bots, and those of your repos
  tako bot run <name>
                     Start a bot, wait for its end, and print its report
  tako bot answer <name> <answer>
                     Answer a bot's question. The bot goes on with it
  tako bot stop <name>
                     Stop a bot that works
  tako bot webhook <name> [--new-secret]
                     Show the address of a bot's webhook, and make its secret
  tako check [folder]...
                     Check your tako files, and those of these folders
  tako restart       Restart takod
  tako mcp relay [--http] <url>
                     Hand an sse server, or with --http a streamable HTTP
                     server, to an agent as a stdio MCP server
  tako --version     Print the versions of tako, takod, and the protocol
  tako --help        Print this help

To open a folder named attach, bot, check, mcp, or restart, write ./attach,
./bot, ./check, ./mcp, or ./restart.";

const BOT_TAKES: &str =
    "takes list, run <name>, answer <name> <answer>, stop <name>, or webhook <name> [--new-secret]";
const NO_FOLDER: &str = "--no-folder";
const NEW_SECRET: &str = "--new-secret";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Open(Vec<OsString>),
    Attach {
        session: OsString,
        arm: Option<OsString>,
    },
    BotList,
    BotRun(OsString),
    BotAnswer {
        name: OsString,
        answer: OsString,
    },
    BotStop(OsString),
    BotWebhook {
        name: OsString,
        secret: Secret,
    },
    Check(Vec<OsString>),
    Restart,
    McpRelay {
        mode: Mode,
        url: String,
    },
    Version,
    Help,
}

pub fn parse(args: Vec<OsString>) -> Result<Command, Failure> {
    let Some(first) = args.first().and_then(|arg| arg.to_str()) else {
        return open(args);
    };
    match first {
        "attach" => attach(&args),
        "bot" => bot(&args),
        "check" => check(&args),
        "restart" => alone(Command::Restart, &args),
        "mcp" => mcp(&args),
        NO_FOLDER => alone(Command::Open(Vec::new()), &args),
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
    let words = &args[1..];
    if let Some(option) = words.iter().find(|arg| is_option(arg)) {
        return Err(usage_failure("is not an option of tako attach", option));
    }
    match words {
        [session] => Ok(attach_command(session, None)),
        [session, arm] => Ok(attach_command(session, Some(arm))),
        _ => Err(usage_failure(
            "takes a session name and at most one arm",
            &args[0],
        )),
    }
}

fn attach_command(session: &OsString, arm: Option<&OsString>) -> Command {
    Command::Attach {
        session: session.clone(),
        arm: arm.cloned(),
    }
}

fn bot(args: &[OsString]) -> Result<Command, Failure> {
    match args {
        [_, word] if word == "list" => Ok(Command::BotList),
        [_, word, name] if word == "run" => Ok(Command::BotRun(name.clone())),
        [_, word, name, answer] if word == "answer" => Ok(Command::BotAnswer {
            name: name.clone(),
            answer: answer.clone(),
        }),
        [_, word, name] if word == "stop" => Ok(Command::BotStop(name.clone())),
        [_, word, name] if word == "webhook" => Ok(Command::BotWebhook {
            name: name.clone(),
            secret: Secret::Keep,
        }),
        [_, word, name, option] if word == "webhook" && option == NEW_SECRET => {
            Ok(Command::BotWebhook {
                name: name.clone(),
                secret: Secret::Replace,
            })
        }
        _ => Err(usage_failure(BOT_TAKES, &args[0])),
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

fn mcp(args: &[OsString]) -> Result<Command, Failure> {
    let words: Vec<&str> = args.iter().filter_map(|arg| arg.to_str()).collect();
    let relay = RELAY_ARGS[1];
    let command = match words.as_slice() {
        [_, word, url] if *word == relay && !url.starts_with('-') => Some((Mode::Sse, *url)),
        [_, word, flag, url] if *word == relay && *flag == RELAY_HTTP_FLAG => {
            Some((Mode::Http, *url))
        }
        _ => None,
    };
    match command {
        Some((mode, url)) if words.len() == args.len() => Ok(Command::McpRelay {
            mode,
            url: url.to_string(),
        }),
        _ => Err(usage_failure("takes relay [--http] <url>", &args[0])),
    }
}

fn open(args: Vec<OsString>) -> Result<Command, Failure> {
    if let Some(no_folder) = args.iter().find(|arg| *arg == NO_FOLDER) {
        return Err(usage_failure("takes no other arguments", no_folder));
    }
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
    fn no_folder_opens_a_session_with_none_and_takes_no_folder() {
        assert_eq!(parse_words(&["--no-folder"]).unwrap(), folders(&[]));
        for words in [["--no-folder", "api"], ["api", "--no-folder"]] {
            let failure = parse_words(&words).unwrap_err().message;
            assert!(
                failure.starts_with("--no-folder takes no other arguments."),
                "{failure}"
            );
        }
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
    fn attach_takes_a_session_and_an_arm_if_you_name_one() {
        let session = OsString::from("api-2");
        assert_eq!(
            parse_words(&["attach", "api-2"]).unwrap(),
            Command::Attach {
                session: session.clone(),
                arm: None
            }
        );
        assert_eq!(
            parse_words(&["attach", "api-2", "writer"]).unwrap(),
            Command::Attach {
                session,
                arm: Some(OsString::from("writer"))
            }
        );
    }

    #[test]
    fn attach_needs_a_session_and_takes_only_one_arm() {
        for words in [&["attach"][..], &["attach", "api", "writer", "tester"]] {
            let failure = parse_words(words).unwrap_err();
            assert!(
                failure
                    .message
                    .starts_with("attach takes a session name and at most one arm.")
            );
        }
        let failure = parse_words(&["attach", "api", "--force"]).unwrap_err();
        assert!(
            failure
                .message
                .starts_with("--force is not an option of tako attach.")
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
    fn bot_takes_list_run_answer_and_stop() {
        assert_eq!(parse_words(&["bot", "list"]).unwrap(), Command::BotList);
        let name = OsString::from("triage");
        assert_eq!(
            parse_words(&["bot", "run", "triage"]).unwrap(),
            Command::BotRun(name.clone())
        );
        assert_eq!(
            parse_words(&["bot", "answer", "triage", "Use main"]).unwrap(),
            Command::BotAnswer {
                name: name.clone(),
                answer: OsString::from("Use main"),
            }
        );
        assert_eq!(
            parse_words(&["bot", "stop", "triage"]).unwrap(),
            Command::BotStop(name)
        );
        let webhook = |secret| Command::BotWebhook {
            name: OsString::from("triage"),
            secret,
        };
        assert_eq!(
            parse_words(&["bot", "webhook", "triage"]).unwrap(),
            webhook(Secret::Keep)
        );
        assert_eq!(
            parse_words(&["bot", "webhook", "triage", "--new-secret"]).unwrap(),
            webhook(Secret::Replace)
        );
        for words in [
            &["bot"][..],
            &["bot", "run"],
            &["bot", "answer", "triage"],
            &["bot", "webhook"],
            &["bot", "webhook", "triage", "again"],
            &["bot", "list", "api"],
        ] {
            let failure = parse_words(words).unwrap_err();
            assert!(failure.message.starts_with("bot takes list, run"));
        }
        assert_eq!(parse_words(&["./bot"]).unwrap(), folders(&["./bot"]));
    }

    #[test]
    fn mcp_relay_takes_a_url_and_an_optional_http_flag() {
        assert_eq!(
            parse_words(&["mcp", "relay", "https://mcp.example.com/sse"]).unwrap(),
            Command::McpRelay {
                mode: Mode::Sse,
                url: "https://mcp.example.com/sse".to_string()
            }
        );
        assert_eq!(
            parse_words(&["mcp", "relay", "--http", "http://127.0.0.1:4000/mcp"]).unwrap(),
            Command::McpRelay {
                mode: Mode::Http,
                url: "http://127.0.0.1:4000/mcp".to_string()
            }
        );
    }

    #[test]
    fn mcp_needs_relay_and_a_url() {
        for words in [
            &["mcp"][..],
            &["mcp", "relay"],
            &["mcp", "serve", "https://mcp.example.com"],
            &["mcp", "relay", "--sse", "https://mcp.example.com"],
        ] {
            let failure = parse_words(words).unwrap_err();
            assert!(
                failure
                    .message
                    .starts_with("mcp takes relay [--http] <url>.")
            );
        }
    }

    #[test]
    fn a_folder_named_mcp_needs_a_path() {
        assert_eq!(parse_words(&["./mcp"]).unwrap(), folders(&["./mcp"]));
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
