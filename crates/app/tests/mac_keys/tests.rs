use std::ops::Range;

use gpui::{Pixels, Size, point, px, size};
use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool};
use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType, NSView};
use objc2_foundation::{NSAttributedString, NSNotFound, NSRange, NSRect, NSString};
use tako_testkit::mac_keys::{MAC_KEYS, MacKey};

use crate::events;
use crate::hidden_window::HiddenWindow;
use crate::probe::{Arrived, Probe};

const NOWHERE: NSRange = NSRange {
    location: NSNotFound as usize,
    length: 0,
};
const A_LETTER: MacKey = MacKey {
    keys: "a",
    action: "",
    code: 0,
    types: "a",
};

type Test = fn(&mut HiddenWindow);

pub fn run() {
    let mut window = HiddenWindow::open();
    let tests: [(&str, Test); 6] = [
        ("each key arrives once", each_key_arrives_once),
        ("a click arrives with its command key", a_click_arrives),
        ("scrolling arrives in pixels", scrolling_arrives),
        ("a letter arrives as text", a_letter_arrives_as_text),
        ("composed text arrives", composed_text_arrives),
        ("macOS can ask about composed text", macos_can_ask),
    ];
    for (name, test) in tests {
        test(&mut window);
        println!("{name}: ok");
    }
}

fn each_key_arrives_once(window: &mut HiddenWindow) {
    let has_brackets = window.is_on_a_us_keyboard();
    for key in &MAC_KEYS {
        if !has_brackets && key.keys.ends_with(['[', ']']) {
            println!("{}: skipped, it needs a US keyboard", key.keys);
            continue;
        }
        let event = events::key_down(key);
        let expected = vec![Arrived::Key(key.keys)];
        let as_a_key = window.after(|view| view.keyDown(&event));
        assert_eq!(as_a_key, expected, "{} in keyDown", key.keys);
        let as_a_shortcut = window.after(|view| press_as_macos(view, &event));
        assert_eq!(as_a_shortcut, expected, "{} as macOS sends it", key.keys);
    }
}

fn press_as_macos(view: &NSView, event: &NSEvent) {
    if !view.performKeyEquivalent(event) {
        view.keyDown(event);
    }
}

fn a_click_arrives(window: &mut HiddenWindow) {
    let place = point(px(120.), px(90.));
    let from_bottom_left = events::from_bottom_left(place, window.height());
    for (flags, with_command) in [
        (NSEventModifierFlags::empty(), false),
        (NSEventModifierFlags::Command, true),
    ] {
        let press = events::mouse(NSEventType::LeftMouseDown, from_bottom_left, flags);
        let release = events::mouse(NSEventType::LeftMouseUp, from_bottom_left, flags);
        let arrived = window.after(|view| {
            view.mouseDown(&press);
            view.mouseUp(&release);
        });
        let click = Arrived::Click {
            at: place,
            with_command,
        };
        assert_eq!(arrived, vec![click]);
    }
}

fn scrolling_arrives(window: &mut HiddenWindow) {
    let place = point(px(120.), px(90.));
    let from_bottom_left = events::from_bottom_left(place, window.height());
    let event = events::scroll(from_bottom_left, 40);
    let arrived = window.after(|view| view.scrollWheel(&event));
    let down = point(px(0.), px(-40.));
    assert_eq!(arrived, vec![Arrived::ScrolledPixels(down)]);
}

fn a_letter_arrives_as_text(window: &mut HiddenWindow) {
    let event = events::key_down(&A_LETTER);
    let arrived = window.after(|view| view.keyDown(&event));
    assert!(
        matches!(arrived.as_slice(), [Arrived::Text(_)]),
        "{arrived:?}"
    );
}

fn composed_text_arrives(window: &mut HiddenWindow) {
    for (text, selected) in [("さ", 1..1), ("さいし", 0..3)] {
        let arrived = window.after(|view| compose(view, text, selected.clone()));
        let composed = Arrived::Composed {
            text: text.to_string(),
            selected: Some(selected),
        };
        assert_eq!(arrived, vec![composed]);
    }
    let arrived = window.after(|view| insert(view, "最初"));
    assert_eq!(arrived, vec![Arrived::Text("最初".to_string())]);

    window.after(|view| compose(view, "し", 1..1));
    let arrived = window.after(|view| {
        let _: () = unsafe { msg_send![view, unmarkText] };
    });
    assert_eq!(arrived, vec![Arrived::StoppedComposing]);
}

fn macos_can_ask(window: &mut HiddenWindow) {
    let is_composing = |view: &NSView| -> bool {
        let answer: Bool = unsafe { msg_send![view, hasMarkedText] };
        answer.as_bool()
    };
    assert!(!is_composing(&window.view));
    window.after(|view| compose(view, "さいし", 3..3));
    assert!(is_composing(&window.view));

    let composed: NSRange = unsafe { msg_send![&window.view, markedRange] };
    assert_eq!(composed, NSRange::new(0, 3));
    assert_eq!(
        size_of_the_list_place(&window.view),
        Probe::place_of_text().size
    );

    window.after(|view| insert(view, "最初"));
    assert!(!is_composing(&window.view));
}

fn size_of_the_list_place(view: &NSView) -> Size<Pixels> {
    let actual: *mut NSRange = std::ptr::null_mut();
    let place: NSRect = unsafe {
        msg_send![view, firstRectForCharacterRange: NSRange::new(0, 1), actualRange: actual]
    };
    size(px(place.size.width as f32), px(place.size.height as f32))
}

fn as_an_input_method_sends(text: &str) -> Retained<NSAttributedString> {
    NSAttributedString::from_nsstring(&NSString::from_str(text))
}

fn compose(view: &NSView, text: &str, selected: Range<usize>) {
    let text = as_an_input_method_sends(text);
    let text: &AnyObject = &text;
    let _: () = unsafe {
        msg_send![
            view,
            setMarkedText: text,
            selectedRange: NSRange::from(selected),
            replacementRange: NOWHERE
        ]
    };
}

fn insert(view: &NSView, text: &str) {
    let text = NSString::from_str(text);
    let text: &AnyObject = &text;
    let _: () = unsafe { msg_send![view, insertText: text, replacementRange: NOWHERE] };
}
