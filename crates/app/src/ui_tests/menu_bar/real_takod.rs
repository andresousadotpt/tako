use std::cell::Cell;
use std::fs;
use std::path::Path;
use std::rc::Rc;

use gpui::{Entity, TestAppContext};
use tako_protocol::bot::BotId;
use tako_testkit::fake_agent::FakeAgentProfile;

use crate::menu_bar::click::{MenuCommand, run};
use crate::menu_bar::model::{Dot, Row};
use crate::menu_bar::source::MenuBar;
use crate::real_takod::RealTakod;
use crate::ui_tests::real_window::wait_until;
use crate::{menu_bar, shell};

const ENDS_AT_ONCE: &str = "/usr/bin/false";
const BOT: &str = "---\nname: fix-ci\n---\n\nFix the flaky test.\n";

fn write_a_bot_that_fails(home: &Path) {
    let program = Path::new(ENDS_AT_ONCE);
    FakeAgentProfile::write(home, program, Path::new("")).unwrap();
    fs::write(home.join("settings.yaml"), "model:\n    agent: fake\n").unwrap();
    fs::create_dir_all(home.join("bots")).unwrap();
    fs::write(home.join("bots/fix-ci.md"), BOT).unwrap();
}

fn needs_you(menu: &Entity<MenuBar>, cx: &mut TestAppContext) -> Vec<String> {
    menu.read_with(cx, |menu, _| {
        let rows = menu.model().rows.iter();
        rows.filter_map(|row| match row {
            Row::Line(Some(Dot::NeedsYou), line) => Some(line.title.clone()),
            _ => None,
        })
        .collect()
    })
}

#[gpui::test]
fn a_bot_that_fails_shows_in_the_menu_and_stop_all_ends_takod(cx: &mut TestAppContext) {
    let takod = RealTakod::start_with(|home, config| {
        config.shipped_agents = Vec::new();
        write_a_bot_that_fails(home);
    });
    cx.executor().allow_parking();
    let quits = Rc::new(Cell::new(0));
    let quit = quits.clone();
    cx.update(|cx| {
        let count = move |_: &mut gpui::App| quit.set(quit.get() + 1);
        shell::start(takod.connector(), Rc::new(count), cx);
    });
    let menu = cx.update(menu_bar::follow_takod);

    let bot = BotId {
        repo: None,
        name: "fix-ci".to_string(),
    };
    takod.client().run_bot(&bot).unwrap();
    wait_until("the line of the bot", cx, |cx| {
        needs_you(&menu, cx) == ["fix-ci failed"]
    });

    cx.update(|cx| run(MenuCommand::StopAllAndQuit, &menu, cx));
    wait_until("the quit", cx, |_| quits.get() == 1);
    wait_until("the end of takod", cx, |_| !takod.answers());
}
