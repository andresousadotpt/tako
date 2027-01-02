mod actions;
mod activity;
mod agent_catalog;
mod appearance;
mod arm_card;
mod arm_chip;
mod arm_ending;
mod arms_page;
mod assets;
mod blank_card;
mod bots_page;
mod brain_map;
mod bundle;
mod clear_card;
mod compare_card;
mod composer;
mod connection;
mod connector;
mod crash_question;
mod debt_reminder;
mod delete_session;
mod diff_colors;
mod editor;
mod entry_rows;
mod explain_card;
mod flash_round;
mod focus;
mod folder_undo;
mod getting_an_agent;
mod guess_card;
mod install_cli;
mod keep_rule;
mod labels;
mod launch;
mod learning_session;
mod link_state;
mod loop_canvas;
mod loop_line;
mod loop_panel;
mod loop_run;
mod main_area;
mod markdown;
mod marked_lines;
mod measure;
mod menu_bar;
mod menus;
mod message_card;
mod message_log;
mod mode_picker;
mod model_picker;
mod new_session;
mod notes_page;
mod on_off;
mod open_in_terminal;
mod pages;
mod palette;
mod parts;
mod path_link;
mod permission_prompt;
mod pick_a_loop;
mod pins;
mod plain_folder;
mod plan_card;
mod practice_page;
mod progress_page;
mod pull_request_story;
mod pull_requests;
mod reading_time;
#[cfg(all(test, debug_assertions))]
mod real_takod;
mod rename_session;
mod repo_card;
mod repo_place;
mod repos_page;
mod restart_question;
mod retro_card;
mod retry;
mod schedules_page;
mod session_header;
mod session_menu;
mod session_status;
mod session_view;
mod sessions;
mod set_times;
mod settings_page;
mod shell;
mod shortcut;
mod shown_notes;
mod side_pane;
mod sidebar;
mod stopwatch;
mod story_body;
mod story_files;
mod story_list;
mod story_order;
mod story_view;
mod tako_home;
mod task_controls;
mod task_rows;
mod terminal_tab;
mod text_width;
mod theme;
mod thread_rows;
mod tool_title;
mod transcript_view;
mod trust;
mod unlisted_changes;
mod why_lines;
mod workspace;

#[cfg(test)]
mod fake_connector;
#[cfg(all(test, target_os = "macos"))]
mod previews;
#[cfg(all(test, target_os = "macos"))]
mod scroll_speed;
#[cfg(test)]
mod ui_tests;

use std::env;
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::App;
use gpui_platform::application;
use tako_crash::Program;
use tako_platform::voiceover;
use tako_protocol::home;
use tako_trace::Output;

use crate::appearance::MacMemory;
use crate::connector::{SocketConnector, start_policy};
use crate::crash_question::KeptOnThisMac;
use crate::launch::{Launch, StartMeasure};
use crate::shortcut::host::Mac;

fn main() -> ExitCode {
    let _trace = tako_trace::init("tako-app", Output::Stderr);
    tako_crash::install(Program::App);
    tako_crash::panic_if_asked();
    let launch = match Launch::from_args(env::args().skip(1), cfg!(debug_assertions)) {
        Ok(launch) => launch,
        Err(error) => {
            eprintln!("tako-app: {error}");
            return ExitCode::from(2);
        }
    };
    let Some(home) = home::tako_home() else {
        eprintln!("tako-app: can't find your home folder. Set HOME or TAKO_HOME.");
        return ExitCode::FAILURE;
    };
    let policy = start_policy(
        bundle::app_bundle().is_some(),
        env::var_os(home::HOME_VARIABLE).is_some(),
    );
    let connector = Arc::new(SocketConnector::new(home::socket_path(&home), policy));
    let app = application().with_assets(assets::source());
    if !voiceover::follow_the_focus() {
        tracing::warn!("VoiceOver can't follow the focus in tako");
    }
    app.on_reopen(shell::show_window);
    app.run(move |cx| {
        tako_home::is_in(home.clone(), cx);
        theme::syntax::read_yours_from(home.clone(), cx);
        if let Some(delay) = launch.quit_after {
            quit_after(delay, cx);
        }
        if launch.parts_sheet {
            parts::sheet::open(cx);
            cx.activate(true);
            return;
        }
        if let Some(file) = launch.measure_typing {
            measure::typing::start(file, connector, cx);
            return;
        }
        match launch.measure_start {
            _ if launch.measure_terminal => measure::terminal::start(connector, cx),
            Some(measure) => measure::start::start(measure, connector, cx),
            None if launch.background => {
                shell::start_in_background(connector, Rc::new(|cx: &mut App| cx.quit()), cx)
            }
            None => {
                shown_notes::keep_on_this_mac(cx);
                let mac = Mac::new(cx);
                shortcut::start(mac, cx);
                appearance::keep_in(MacMemory, cx);
                crash_question::ask_about_crashes_in(home, KeptOnThisMac, cx);
                shell::start(connector, Rc::new(|cx: &mut App| cx.quit()), cx);
            }
        }
        shell::ask_before_macos_quits_tako(cx);
        if let Err(error) = menu_bar::add(cx) {
            eprintln!("tako-app: can't add the menu bar item: {error}");
        }
        if !launch.background && launch.measure_start != Some(StartMeasure::NoDraw) {
            cx.activate(true);
        }
    });
    ExitCode::SUCCESS
}

fn quit_after(delay: Duration, cx: &mut App) {
    cx.spawn(async move |cx| {
        cx.background_executor().timer(delay).await;
        cx.update(|cx| cx.quit());
    })
    .detach();
}
