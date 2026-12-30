use gpui::{Keystroke, Pixels, Point};
use objc2::rc::Retained;
use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType};
use objc2_core_foundation::CGPoint;
use objc2_core_graphics::{CGEvent, CGScrollEventUnit};
use objc2_foundation::{NSPoint, NSString};
use tako_testkit::mac_keys::MacKey;

const LIGHT_PRESS: f32 = 1.;

pub fn key_down(key: &MacKey) -> Retained<NSEvent> {
    let types = NSString::from_str(key.types);
    let is_a_repeat = false;
    NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
        NSEventType::KeyDown,
        NSPoint::ZERO,
        flags_of(key),
        0.,
        0,
        None,
        &types,
        &types,
        is_a_repeat,
        key.code,
    )
    .unwrap()
}

fn is_a_function_key(character: char) -> bool {
    ('\u{f700}'..='\u{f747}').contains(&character)
}

fn flags_of(key: &MacKey) -> NSEventModifierFlags {
    let held = Keystroke::parse(key.keys).unwrap().modifiers;
    let has_no_character = key.types.starts_with(is_a_function_key);
    [
        (held.shift, NSEventModifierFlags::Shift),
        (held.control, NSEventModifierFlags::Control),
        (held.alt, NSEventModifierFlags::Option),
        (held.platform, NSEventModifierFlags::Command),
        (has_no_character, NSEventModifierFlags::Function),
    ]
    .into_iter()
    .filter(|(is_held, _)| *is_held)
    .fold(NSEventModifierFlags::empty(), |flags, (_, flag)| {
        flags | flag
    })
}

pub fn mouse(
    kind: NSEventType,
    from_bottom_left: NSPoint,
    flags: NSEventModifierFlags,
) -> Retained<NSEvent> {
    NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
        kind,
        from_bottom_left,
        flags,
        0.,
        0,
        None,
        0,
        1,
        LIGHT_PRESS,
    )
    .unwrap()
}

pub fn scroll(from_bottom_left: NSPoint, pixels_down: i32) -> Retained<NSEvent> {
    let one_wheel = 1;
    let event = CGEvent::new_scroll_wheel_event2(
        None,
        CGScrollEventUnit::Pixel,
        one_wheel,
        -pixels_down,
        0,
        0,
    )
    .unwrap();
    CGEvent::set_location(Some(&event), CGPoint::ZERO);
    let top_of_the_screen = NSEvent::eventWithCGEvent(&event)
        .unwrap()
        .locationInWindow();
    let from_the_top = CGPoint::new(from_bottom_left.x, top_of_the_screen.y - from_bottom_left.y);
    CGEvent::set_location(Some(&event), from_the_top);
    NSEvent::eventWithCGEvent(&event).unwrap()
}

pub fn from_bottom_left(place: Point<Pixels>, height: Pixels) -> NSPoint {
    NSPoint::new(f64::from(place.x), f64::from(height - place.y))
}
