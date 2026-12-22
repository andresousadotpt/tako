use super::*;

const COPIES_STOLEN: &str = "\u{1b}]52;c;c3RvbGVu\u{7}";
const COPIES_TWO_LINES: &str = "\u{1b}]52;c;b25lCnR3bwo=\u{7}";

fn terminal_running(program: &str) -> Value {
    let mut running = terminal("1");
    running["program"] = json!(program);
    running
}

fn open_running(program: &str, cx: &mut TestAppContext) -> Harness {
    let harness = open_with("api % ", &[terminal_running(program)], cx);
    wait_for_text(&harness, "api %", cx);
    put_on_the_clipboard("mine", cx);
    harness
}

fn notice(harness: &Harness, cx: &mut TestAppContext) -> Option<String> {
    let view = view(harness, cx);
    cx.read_entity(&view, |view, _| view.shown_notice().map(str::to_string))
}

fn wait_for_notice(harness: &Harness, text: &str, cx: &mut TestAppContext) {
    wait_until(text, cx, |cx| notice(harness, cx).as_deref() == Some(text));
}

fn print_and_wait(harness: &Harness, output: &str, cx: &mut TestAppContext) {
    print(harness, output);
    print(harness, "end of the check");
    wait_for_text(harness, "end of the check", cx);
}

#[gpui::test]
fn a_program_copies_and_you_see_a_notice(cx: &mut TestAppContext) {
    let harness = open_running("vim", cx);
    print(&harness, COPIES_TWO_LINES);
    wait_for_notice(&harness, "vim copied 2 lines to your clipboard", cx);
    assert!(harness.is_on_screen("copy-notice", cx));
    assert_eq!(copied(cx).as_deref(), Some("one\ntwo\n"));
    assert!(got_nothing(&harness));

    cx.executor().advance_clock(Duration::from_millis(3_900));
    cx.run_until_parked();
    assert!(harness.is_on_screen("copy-notice", cx));
    cx.executor().advance_clock(Duration::from_millis(200));
    wait_until_gone(&harness, "copy-notice", cx);
}

#[gpui::test]
fn a_new_copy_replaces_the_notice_and_starts_the_time_again(cx: &mut TestAppContext) {
    let harness = open_running("vim", cx);
    print(&harness, COPIES_TWO_LINES);
    wait_for_notice(&harness, "vim copied 2 lines to your clipboard", cx);
    cx.executor().advance_clock(Duration::from_secs(3));
    print(&harness, COPIES_STOLEN);
    wait_for_notice(&harness, "vim copied 1 line to your clipboard", cx);
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
    assert!(harness.is_on_screen("copy-notice", cx));
}

#[gpui::test]
fn no_program_in_front_is_a_program(cx: &mut TestAppContext) {
    let harness = open_with("api % ", &[terminal("1")], cx);
    wait_for_text(&harness, "api %", cx);
    print(&harness, COPIES_STOLEN);
    wait_for_notice(&harness, "A program copied 1 line to your clipboard", cx);
}

#[gpui::test]
fn a_program_never_gets_what_you_copied(cx: &mut TestAppContext) {
    let harness = open_running("vim", cx);
    print_and_wait(&harness, "\u{1b}]52;c;?\u{7}\u{1b}]52;p;?\u{7}", cx);
    assert!(got_nothing(&harness));
    assert_eq!(copied(cx).as_deref(), Some("mine"));
}

#[gpui::test]
fn only_text_that_isnt_too_long_is_copied(cx: &mut TestAppContext) {
    let harness = open_running("vim", cx);
    let too_long = "YWFh".repeat(1024 * 1024 / 3 + 1);
    for refused in ["//79", "", &too_long] {
        print_and_wait(&harness, &format!("\u{1b}]52;c;{refused}\u{7}\u{1b}c"), cx);
        assert_eq!(copied(cx).as_deref(), Some("mine"));
        assert_eq!(notice(&harness, cx), None);
    }
}

#[gpui::test]
fn without_focus_a_program_copies_nothing(cx: &mut TestAppContext) {
    let harness = open_running("vim", cx);
    let window = harness.window(cx);
    window.update(cx, |_, window, cx| window.blur(cx)).unwrap();
    print_and_wait(&harness, COPIES_STOLEN, cx);
    assert_eq!(copied(cx).as_deref(), Some("mine"));
    assert_eq!(notice(&harness, cx), None);
}

#[gpui::test]
fn in_a_window_behind_another_a_program_copies_nothing(cx: &mut TestAppContext) {
    let harness = open_running("vim", cx);
    pointer(&harness, cx).deactivate_window();
    print_and_wait(&harness, COPIES_STOLEN, cx);
    assert_eq!(copied(cx).as_deref(), Some("mine"));
    assert_eq!(notice(&harness, cx), None);
}

#[gpui::test]
fn the_notice_sits_above_go_to_the_end(cx: &mut TestAppContext) {
    let harness = open_running("vim", cx);
    let lines: String = (0..300).map(|line| format!("line {line}\r\n")).collect();
    print(&harness, &lines);
    wait_for_text(&harness, "line 299", cx);
    scroll(&harness, 400., cx);
    wait_for(&harness, "go-to-the-end", cx);
    print(&harness, COPIES_STOLEN);
    wait_for(&harness, "copy-notice", cx);
    let mut window = pointer(&harness, cx);
    let button = window.debug_bounds("go-to-the-end").unwrap();
    let notice = window.debug_bounds("copy-notice").unwrap();
    assert!(notice.bottom() < button.top());
}
