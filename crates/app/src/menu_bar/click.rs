use gpui::{App, Entity};
use tako_protocol::notifier::{About, NotificationKey};

use super::model::Opens;
use super::source::MenuBar;
use crate::shell;

const OPEN_TAKO: &str = "open-tako";
const PRACTICE_ITEM: &str = "practice-item";
pub const STOP_ALL_AND_QUIT: &str = "stop-all-and-quit";

#[derive(Debug, Clone, PartialEq)]
pub enum MenuCommand {
    Open(Opens),
    StopAllAndQuit,
}

pub fn id_of(opens: &Opens) -> String {
    match opens {
        Opens::Tako => OPEN_TAKO.to_string(),
        Opens::ThePracticeItem => PRACTICE_ITEM.to_string(),
        Opens::About(about) => about.key().0,
    }
}

pub fn command_of(id: &str) -> Option<MenuCommand> {
    match id {
        OPEN_TAKO => Some(MenuCommand::Open(Opens::Tako)),
        PRACTICE_ITEM => Some(MenuCommand::Open(Opens::ThePracticeItem)),
        STOP_ALL_AND_QUIT => Some(MenuCommand::StopAllAndQuit),
        _ => {
            let about = NotificationKey(id.to_string()).about()?;
            Some(MenuCommand::Open(Opens::About(about)))
        }
    }
}

pub fn run(command: MenuCommand, menu: &Entity<MenuBar>, cx: &mut App) {
    match command {
        MenuCommand::StopAllAndQuit => shell::stop_all_and_quit(cx),
        MenuCommand::Open(Opens::Tako) => shell::show_window(cx),
        MenuCommand::Open(Opens::About(about)) => open(about, cx),
        MenuCommand::Open(Opens::ThePracticeItem) => match menu.read(cx).practice_now(cx) {
            Some((session, item)) => shell::start_a_flash_round(session, item, cx),
            None => open(About::Practice, cx),
        },
    }
}

fn open(about: About, cx: &mut App) {
    if let About::Session(session) = &about
        && shell::connection(cx).read(cx).session(session).is_none()
    {
        return shell::show_window(cx);
    }
    shell::open(about.into(), cx).detach();
}

#[cfg(test)]
mod tests {
    use tako_protocol::bot::BotId;
    use tako_protocol::types::SessionId;

    use super::*;

    #[test]
    fn each_line_of_the_menu_runs_its_own_command() {
        let bot = BotId {
            repo: None,
            name: "fix-ci".to_string(),
        };
        for opens in [
            Opens::Tako,
            Opens::ThePracticeItem,
            Opens::About(About::Session(SessionId("api".to_string()))),
            Opens::About(About::Bot(bot)),
        ] {
            let command = command_of(&id_of(&opens));
            assert_eq!(command, Some(MenuCommand::Open(opens)));
        }
        let stop = command_of(STOP_ALL_AND_QUIT);
        assert_eq!(stop, Some(MenuCommand::StopAllAndQuit));
        assert_eq!(command_of("other"), None);
    }
}
