use gpui::Keystroke;
use tako_testkit::mac_keys::MAC_KEYS;

use super::*;

#[gpui::test]
fn tako_runs_the_action_of_each_key_that_macos_sends(cx: &mut TestAppContext) {
    let _harness = Harness::start(cx);
    cx.update(|cx| {
        let keymap = cx.key_bindings();
        let keymap = keymap.borrow();
        for key in &MAC_KEYS {
            let pressed = Keystroke::parse(key.keys).unwrap();
            let runs = keymap
                .bindings()
                .filter(|binding| {
                    binding.match_keystrokes(std::slice::from_ref(&pressed)) == Some(false)
                })
                .any(|binding| binding.action().name() == key.action);
            assert!(runs, "{} doesn't run {}", key.keys, key.action);
        }
    });
}
