use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

use tako_platform::account::Account;
use tako_platform::pty::{PtyCommand, StartAs};
use tako_protocol::VERSION;

const FIRST_PATH: &str = "/usr/bin:/bin:/usr/sbin:/sbin";
const ABOUT_THE_TERMINAL: [(&str, &str); 4] = [
    ("TERM", "xterm-256color"),
    ("COLORTERM", "truecolor"),
    ("TERM_PROGRAM", "tako"),
    ("TERM_PROGRAM_VERSION", VERSION),
];

pub fn about_the_terminal() -> impl Iterator<Item = (String, OsString)> {
    ABOUT_THE_TERMINAL
        .into_iter()
        .map(|(name, value)| (name.to_string(), value.into()))
}

pub fn login_shell(account: Account, folder: PathBuf) -> PtyCommand {
    PtyCommand {
        env: environment(&account),
        program: account.shell,
        start_as: StartAs::LoginShell,
        folder,
    }
}

pub fn title_of(shell: &Path) -> String {
    shell
        .file_name()
        .unwrap_or(shell.as_os_str())
        .to_string_lossy()
        .into_owned()
}

pub fn reason(error: &io::Error) -> String {
    let text = error.to_string();
    let text = text
        .split_once(" (os error")
        .map_or(text.as_str(), |(reason, _)| reason);
    let mut letters = text.chars();
    match letters.next() {
        Some(first) => first.to_lowercase().chain(letters).collect(),
        None => String::new(),
    }
}

fn environment(account: &Account) -> BTreeMap<String, OsString> {
    let optional = [
        ("TMPDIR", account.temp_folder.as_deref()),
        ("SSH_AUTH_SOCK", account.ssh_agent.as_deref()),
    ];
    let yours = [
        ("PATH", FIRST_PATH.as_ref()),
        ("HOME", account.home.as_os_str()),
        ("SHELL", account.shell.as_os_str()),
        ("USER", account.name.as_ref()),
        ("LOGNAME", account.name.as_ref()),
        ("LANG", account.locale.as_ref()),
    ];
    yours
        .into_iter()
        .chain(
            optional
                .into_iter()
                .filter_map(|(name, path)| Some((name, path?.as_os_str()))),
        )
        .map(|(name, value)| (name.to_string(), value.to_os_string()))
        .chain(about_the_terminal())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account() -> Account {
        Account {
            name: "example".to_string(),
            home: PathBuf::from("/Users/example"),
            shell: PathBuf::from("/bin/zsh"),
            temp_folder: Some(PathBuf::from("/var/folders/ab/T/")),
            ssh_agent: Some(PathBuf::from("/private/tmp/launchd/Listeners")),
            locale: "en_US.UTF-8".to_string(),
        }
    }

    fn lines(account: Account) -> Vec<String> {
        login_shell(account, PathBuf::from("/repos/api"))
            .env
            .iter()
            .map(|(name, value)| format!("{name}={}", value.to_string_lossy()))
            .collect()
    }

    #[test]
    fn the_environment_is_exactly_this_list() {
        let version = format!("TERM_PROGRAM_VERSION={VERSION}");
        assert_eq!(
            lines(account()),
            [
                "COLORTERM=truecolor",
                "HOME=/Users/example",
                "LANG=en_US.UTF-8",
                "LOGNAME=example",
                "PATH=/usr/bin:/bin:/usr/sbin:/sbin",
                "SHELL=/bin/zsh",
                "SSH_AUTH_SOCK=/private/tmp/launchd/Listeners",
                "TERM=xterm-256color",
                "TERM_PROGRAM=tako",
                version.as_str(),
                "TMPDIR=/var/folders/ab/T/",
                "USER=example",
            ]
        );
    }

    #[test]
    fn what_macos_doesnt_know_is_left_out() {
        let lines = lines(Account {
            temp_folder: None,
            ssh_agent: None,
            ..account()
        });
        assert!(!lines.iter().any(|line| line.starts_with("TMPDIR")));
        assert!(!lines.iter().any(|line| line.starts_with("SSH_AUTH_SOCK")));
    }

    #[test]
    fn a_reason_fits_in_a_sentence() {
        let error = io::Error::from_raw_os_error(libc::EACCES);
        assert_eq!(reason(&error), "permission denied");
        assert_eq!(reason(&io::Error::other("No.")), "no.");
    }

    #[test]
    fn the_first_title_is_the_shells_name() {
        assert_eq!(title_of(Path::new("/bin/zsh")), "zsh");
    }
}
