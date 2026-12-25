use gpui::{App, FocusHandle, InteractiveElement, KeyBinding, NoAction, Window, actions};

use crate::terminal_tab;

pub const BUTTON: &str = "Button";
const ANYWHERE: &str = "Workspace";

actions!(focus, [FocusNext, FocusPrevious]);

pub fn bind_keys(cx: &mut App) {
    let outside_a_terminal = format!("{ANYWHERE} && !{}", terminal_tab::KEY_CONTEXT);
    let context = Some(outside_a_terminal.as_str());
    cx.bind_keys([
        KeyBinding::new("tab", FocusNext, context),
        KeyBinding::new("shift-tab", FocusPrevious, context),
        KeyBinding::new("enter", NoAction {}, Some(BUTTON)),
        KeyBinding::new("space", NoAction {}, Some(BUTTON)),
    ]);
}

pub fn moves_everywhere<E: InteractiveElement>(element: E) -> E {
    element
        .on_action(|_: &FocusNext, window, cx| window.focus_next(cx))
        .on_action(|_: &FocusPrevious, window, cx| window.focus_prev(cx))
}

pub fn stays_inside<E: InteractiveElement>(element: E, focus: &FocusHandle) -> E {
    let (after, before) = (focus.clone(), focus.clone());
    element
        .on_action(move |_: &FocusNext, window, cx| {
            move_inside(&after, Window::focus_next, window, cx)
        })
        .on_action(move |_: &FocusPrevious, window, cx| {
            move_inside(&before, Window::focus_prev, window, cx)
        })
}

fn move_inside(
    outer: &FocusHandle,
    step: fn(&mut Window, &mut App),
    window: &mut Window,
    cx: &mut App,
) {
    let start = window.focused(cx);
    loop {
        step(window, cx);
        let now = window.focused(cx);
        if outer.contains_focused(window, cx) || now == start {
            return;
        }
    }
}
