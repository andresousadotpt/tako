use std::ops::Range;

use gpui::EntityInputHandler;

use super::links_and_clipboard::{focus_the_terminal, shell_with};
use super::*;

const AT_THE_CURSOR: &str = "terminal/74-links-and-clipboard.png";
const AT_THE_EDGE: &str = "terminal/129-composed-text-at-the-edge.png";
const PANEL_HEIGHT: f32 = 281.;
const SECOND_ROW: f32 = 475.;
const TOO_LONG: &str = "さいしこうのかいすうをへらして、まちじかんをながくする。\
どうきのしっぱいをユーザーにみせないで、つぎのどうきでまたためす。";

fn compose(stage: &mut Stage, text: &'static str, selected: Option<Range<usize>>) {
    focus_the_terminal(stage);
    stage.change(|workspace, window, cx| {
        let pane = workspace.session_view().read(cx).side_pane().clone();
        let tab = pane.read(cx).terminal().clone();
        let view = tab.read(cx).picked_view().cloned();
        view.expect("no terminal is on screen")
            .update(cx, |view, cx| {
                view.replace_and_mark_text_in_range(None, text, selected, window, cx);
            });
    });
    stage.settle();
}

fn preview_at_the_cursor(name: &str, act: fn(&mut Stage)) {
    preview_terminal(
        name,
        part_of(AT_THE_CURSOR, TOP_RIGHT),
        PANEL_WITHOUT_TABS,
        &shell_with(outputs::COMMIT_MESSAGE, act),
    );
}

fn preview_at_the_edge(name: &str, left: f32, top: f32, act: fn(&mut Stage)) {
    let drawn = area(left, top, PANEL.width, PANEL_HEIGHT);
    preview_terminal(
        name,
        part_of(AT_THE_EDGE, drawn),
        shell_of_height(PANEL_HEIGHT),
        &shell_with(outputs::LONG_COMMIT_MESSAGE, act),
    );
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn terminal_input_method_screens() {
    preview_at_the_cursor("74-input-method", |stage| compose(stage, "さいし", None));
    preview_at_the_cursor("74-dead-key", |stage| compose(stage, "´", None));
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn terminal_composed_text_at_the_edge_screens() {
    preview_at_the_edge("129-fits", TOP_LEFT.left, TOP_LEFT.top, |stage| {
        compose(stage, "さいしこう", None);
    });
    preview_at_the_edge("129-moves-left", TOP_RIGHT.left, TOP_RIGHT.top, |stage| {
        compose(stage, "さいしこうのかいすうをへらす", None);
    });
    preview_at_the_edge("129-converts-a-part", TOP_LEFT.left, SECOND_ROW, |stage| {
        compose(stage, "再試行の回数を減らす", Some(4..7));
    });
    preview_at_the_edge(
        "129-longer-than-the-row",
        TOP_RIGHT.left,
        SECOND_ROW,
        |stage| {
            compose(stage, TOO_LONG, None);
        },
    );
}
