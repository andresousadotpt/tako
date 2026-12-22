use std::io::Write;

use gpui::EntityInputHandler;

use super::*;

const LINKS_AND_CLIPBOARD: &str = "terminal/74-links-and-clipboard.png";
const TABS_OF_TERMINALS: f32 = 36.;

const fn in_the_text(left: f32, row: f32) -> Point<f32> {
    in_the_pane(16. + left, TABS_OF_TERMINALS + 12. + 18. * row + 9.)
}

fn point_with_cmd(stage: &mut Stage, position: Point<f32>) {
    let position = point(px(position.x), px(position.y));
    stage.send(PlatformInput::MouseMove(MouseMoveEvent {
        position,
        pressed_button: None,
        modifiers: Modifiers::command(),
    }));
}

fn select(stage: &mut Stage, from: Point<f32>, to: Point<f32>) {
    let place = |at: Point<f32>| point(px(at.x), px(at.y));
    stage.send(PlatformInput::MouseDown(MouseDownEvent {
        position: place(from),
        button: MouseButton::Left,
        click_count: 1,
        ..MouseDownEvent::default()
    }));
    stage.send(PlatformInput::MouseMove(MouseMoveEvent {
        position: place(to),
        pressed_button: Some(MouseButton::Left),
        modifiers: Modifiers::none(),
    }));
    stage.send(PlatformInput::MouseUp(MouseUpEvent {
        position: place(to),
        button: MouseButton::Left,
        click_count: 1,
        ..MouseUpEvent::default()
    }));
}

fn focus_the_terminal(stage: &mut Stage) {
    stage.click(in_the_text(500., 9.));
}

fn print(stage: &mut Stage, output: &str) {
    stage
        .connector
        .last_shell(|shell| shell.socket.write_all(output.as_bytes()).unwrap());
    stage.settle();
}

fn copy_five_lines(stage: &mut Stage) {
    focus_the_terminal(stage);
    print(stage, outputs::FIVE_LINES_COPIED);
}

fn compose(stage: &mut Stage, text: &'static str) {
    focus_the_terminal(stage);
    stage.change(|workspace, window, cx| {
        let pane = workspace.session_view().read(cx).side_pane().clone();
        let tab = pane.read(cx).terminal().clone();
        let view = tab.read(cx).picked_view().cloned();
        view.expect("no terminal is on screen")
            .update(cx, |view, cx| {
                view.replace_and_mark_text_in_range(None, text, None, window, cx);
            });
    });
    stage.settle();
}

fn drawn(area: Area) -> Mockup {
    part_of(LINKS_AND_CLIPBOARD, area)
}

fn shell_with(output: &'static str, act: fn(&mut Stage)) -> Setup {
    Setup {
        terminals: vec![sample_terminal("1", "sync-service", "zsh")],
        output,
        prepare: nothing,
        act,
    }
}

fn long_link(length: usize) -> String {
    let address = format!(
        "https://example.com/reports?token={}",
        "0123456789abcdef".repeat(length / 16)
    );
    format!("\u{1b}]8;;{address}\u{1b}\\the full report\u{1b}]8;;\u{1b}\\\r\n")
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn terminal_link_screens() {
    let web = shell_with(outputs::PULL_REQUEST, |stage| {
        point_with_cmd(stage, in_the_text(100., 4.));
    });
    preview_terminal("74-link", drawn(TOP_LEFT), PANEL_WITHOUT_TABS, &web);
    let file = shell_with(outputs::FILE_LINK, |stage| {
        point_with_cmd(stage, in_the_text(60., 1.));
    });
    preview_terminal(
        "74-link-that-doesnt-open",
        drawn(BOTTOM_RIGHT),
        PANEL_WITHOUT_TABS,
        &file,
    );
    let mail = shell_with(outputs::MAIL_LINK, |stage| {
        point_with_cmd(stage, in_the_text(60., 1.));
    });
    preview_terminal(
        "74-mail-link",
        drawn(BOTTOM_RIGHT),
        PANEL_WITHOUT_TABS,
        &mail,
    );
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn terminal_long_link_screens() {
    let over_more_lines = shell_with("", |stage| {
        print(stage, &long_link(256));
        point_with_cmd(stage, in_the_text(60., 0.));
    });
    preview_terminal(
        "74-long-link",
        drawn(TOP_LEFT),
        PANEL_WITHOUT_TABS,
        &over_more_lines,
    );
    let cut = shell_with("", |stage| {
        print(stage, &long_link(1_984));
        point_with_cmd(stage, in_the_text(60., 0.));
    });
    preview_terminal("74-longest-link", drawn(TOP_LEFT), PANEL_WITHOUT_TABS, &cut);
    let in_the_corner = shell_with("\u{1b}[13;72H", |stage| {
        print(
            stage,
            "\u{1b}]8;;https://example.com/sync-service/pull/218\u{1b}\\#218",
        );
        print(stage, "\u{1b}]8;;\u{1b}\\\u{1b}[H");
        point_with_cmd(stage, in_the_text(7.2 * 72.5, 12.));
    });
    preview_terminal(
        "74-link-in-the-corner",
        drawn(TOP_LEFT),
        PANEL_WITHOUT_TABS,
        &in_the_corner,
    );
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn terminal_input_method_screens() {
    let composing = shell_with(outputs::COMMIT_MESSAGE, |stage| compose(stage, "さいし"));
    preview_terminal(
        "74-input-method",
        drawn(TOP_RIGHT),
        PANEL_WITHOUT_TABS,
        &composing,
    );
    let dead_key = shell_with(outputs::COMMIT_MESSAGE, |stage| compose(stage, "´"));
    preview_terminal(
        "74-dead-key",
        drawn(TOP_RIGHT),
        PANEL_WITHOUT_TABS,
        &dead_key,
    );
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn terminal_clipboard_screens() {
    let mut vim = sample_terminal("1", "sync-service", "vim");
    vim["program"] = json!("vim");
    let from_vim = Setup {
        terminals: vec![vim],
        output: outputs::VIM,
        prepare: nothing,
        act: copy_five_lines,
    };
    preview_terminal(
        "74-clipboard",
        drawn(BOTTOM_LEFT),
        PANEL_WITHOUT_TABS,
        &from_vim,
    );
    let from_no_program = shell_with(outputs::FILE_LINK, copy_five_lines);
    preview_terminal(
        "74-clipboard-no-program",
        drawn(BOTTOM_LEFT),
        PANEL_WITHOUT_TABS,
        &from_no_program,
    );
    let scrolled_up = shell_with(outputs::LOG, |stage| {
        focus_the_terminal(stage);
        stage.scroll(in_the_text(300., 5.), 400.);
        print(stage, outputs::FIVE_LINES_COPIED);
    });
    preview_terminal(
        "74-clipboard-scrolled-up",
        drawn(BOTTOM_LEFT),
        PANEL_WITHOUT_TABS,
        &scrolled_up,
    );
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn terminal_selection_screens() {
    let selected = shell_with(outputs::LOG, |stage| {
        stage.scroll(in_the_text(300., 5.), 400.);
        select(
            stage,
            in_the_text(7.2 * 10.1, 1.),
            in_the_text(7.2 * 36.9, 2.),
        );
    });
    preview_terminal(
        "69-selected",
        part_of("terminal/69-colors.png", area(48., 390., 660., 158.)),
        PANEL_WITHOUT_TABS,
        &selected,
    );
}
