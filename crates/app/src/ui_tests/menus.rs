use gpui::{Action, App, OwnedMenuItem};

use super::*;

fn actions_of(items: Vec<OwnedMenuItem>) -> Vec<Box<dyn Action>> {
    items
        .into_iter()
        .flat_map(|item| match item {
            OwnedMenuItem::Action { action, .. } => vec![action],
            OwnedMenuItem::Submenu(menu) => actions_of(menu.items),
            _ => Vec::new(),
        })
        .collect()
}

fn keys_that_do_something_else(action: &dyn Action, cx: &App) -> Vec<String> {
    let keymap = cx.key_bindings();
    let keymap = keymap.borrow();
    let shown: Vec<_> = keymap.bindings_for_action(action).collect();
    keymap
        .bindings()
        .filter(|other| !other.action().partial_eq(action))
        .filter(|other| {
            shown
                .iter()
                .any(|shown| shown.keystrokes() == other.keystrokes())
        })
        .map(|other| format!("{:?} is also {}", action.name(), other.action().name()))
        .collect()
}

#[gpui::test]
fn a_key_in_a_menu_does_nothing_else_in_tako(cx: &mut TestAppContext) {
    let _harness = Harness::start(cx);
    let conflicts = cx.update(|cx| {
        let menus = cx.get_menus().unwrap();
        let actions: Vec<_> = menus
            .into_iter()
            .flat_map(|menu| actions_of(menu.items))
            .collect();
        assert!(!actions.is_empty());
        actions
            .iter()
            .flat_map(|action| keys_that_do_something_else(action.as_ref(), cx))
            .collect::<Vec<_>>()
    });
    assert_eq!(conflicts, Vec::<String>::new());
}
