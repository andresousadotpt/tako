use std::ffi::c_int;
use std::mem;
use std::ptr;

use super::GhosttyCore;
use super::owned::Owned;
use super::sys::{self, key, modifier, mouse, terminal_data};
use crate::GridSize;
use crate::core::{CoreFailed, UnsafePaste};
use crate::input::{Input, Key, KeyPress, Modifiers, MouseAction, MouseButton, MouseEvent};

const BRACKETED_PASTE_END: &str = "\x1b[201~";
const USUAL_SEQUENCE_BYTES: usize = 128;
const WHEEL_LINES: usize = 3;

pub(super) struct Encoders {
    keys: Owned<sys::KeyEncoder>,
    key: Owned<sys::KeyEvent>,
    mice: Owned<sys::MouseEncoder>,
    mouse: Owned<sys::MouseEvent>,
    buttons_held: u8,
}

impl Encoders {
    fn new() -> Result<Encoders, CoreFailed> {
        let encoders = Encoders {
            keys: Owned::create(sys::ghostty_key_encoder_free, |out| unsafe {
                sys::ghostty_key_encoder_new(ptr::null(), out)
            })?,
            key: Owned::create(sys::ghostty_key_event_free, |out| unsafe {
                sys::ghostty_key_event_new(ptr::null(), out)
            })?,
            mice: Owned::create(sys::ghostty_mouse_encoder_free, |out| unsafe {
                sys::ghostty_mouse_encoder_new(ptr::null(), out)
            })?,
            mouse: Owned::create(sys::ghostty_mouse_event_free, |out| unsafe {
                sys::ghostty_mouse_event_new(ptr::null(), out)
            })?,
            buttons_held: 0,
        };
        let only_new_cells = true;
        unsafe {
            sys::ghostty_mouse_encoder_set(
                encoders.mice.raw(),
                mouse::OPTION_TRACK_LAST_CELL,
                ptr::from_ref(&only_new_cells).cast(),
            );
        }
        Ok(encoders)
    }

    fn encode_key(&self, terminal: *mut sys::Terminal, press: &KeyPress) -> Vec<u8> {
        let (code, unshifted) = library_key(press.key);
        let text = typed_text(press);
        let modifiers = library_modifiers(press.modifiers);
        let consumed = if press.modifiers.control || text.is_empty() {
            0
        } else {
            modifiers & (modifier::SHIFT | modifier::ALT)
        };
        let action = if press.repeated {
            key::REPEAT
        } else {
            key::PRESS
        };
        let (encoder, event) = (self.keys.raw(), self.key.raw());
        unsafe {
            sys::ghostty_key_encoder_set_from_terminal(encoder, terminal);
            sys::ghostty_key_event_set_action(event, action);
            sys::ghostty_key_event_set_key(event, code);
            sys::ghostty_key_event_set_mods(event, modifiers);
            sys::ghostty_key_event_set_consumed_mods(event, consumed);
            sys::ghostty_key_event_set_unshifted_codepoint(event, unshifted);
            sys::ghostty_key_event_set_utf8(event, sys::Bytes::of(text.as_bytes()));
        }
        let encoded = to_vec(|buffer, len, written| unsafe {
            sys::ghostty_key_encoder_encode(encoder, event, buffer, len, written)
        });
        unsafe { sys::ghostty_key_event_set_utf8(event, sys::Bytes::EMPTY) };
        encoded
    }

    fn encode_mouse(
        &mut self,
        terminal: *mut sys::Terminal,
        size: GridSize,
        event: MouseEvent,
    ) -> Vec<u8> {
        self.note_held_buttons(event.action);
        let (action, button) = match event.action {
            MouseAction::Press(button) => (mouse::PRESS, Some(button)),
            MouseAction::Release(button) => (mouse::RELEASE, Some(button)),
            MouseAction::Move(button) => (mouse::MOTION, button),
        };
        let cell_width = u32::from(size.cell_width);
        let cell_height = u32::from(size.cell_height);
        let mouse_size = sys::MouseSize {
            size: mem::size_of::<sys::MouseSize>(),
            screen_width: u32::from(size.columns) * cell_width,
            screen_height: u32::from(size.rows) * cell_height,
            cell_width,
            cell_height,
            padding_top: 0,
            padding_bottom: 0,
            padding_right: 0,
            padding_left: 0,
        };
        let button_held = self.buttons_held > 0;
        let position = sys::MousePosition {
            x: event.x,
            y: event.y,
        };
        let (encoder, target) = (self.mice.raw(), self.mouse.raw());
        unsafe {
            sys::ghostty_mouse_encoder_set_from_terminal(encoder, terminal);
            sys::ghostty_mouse_encoder_set(
                encoder,
                mouse::OPTION_SIZE,
                ptr::from_ref(&mouse_size).cast(),
            );
            sys::ghostty_mouse_encoder_set(
                encoder,
                mouse::OPTION_BUTTON_HELD,
                ptr::from_ref(&button_held).cast(),
            );
            sys::ghostty_mouse_event_set_action(target, action);
            match button {
                Some(button) => sys::ghostty_mouse_event_set_button(target, library_button(button)),
                None => sys::ghostty_mouse_event_clear_button(target),
            };
            sys::ghostty_mouse_event_set_mods(target, library_modifiers(event.modifiers));
            sys::ghostty_mouse_event_set_position(target, position);
        }
        to_vec(|buffer, len, written| unsafe {
            sys::ghostty_mouse_encoder_encode(encoder, target, buffer, len, written)
        })
    }

    fn note_held_buttons(&mut self, action: MouseAction) {
        match action {
            MouseAction::Press(MouseButton::Left | MouseButton::Right | MouseButton::Middle) => {
                self.buttons_held = self.buttons_held.saturating_add(1);
            }
            MouseAction::Release(_) => self.buttons_held = self.buttons_held.saturating_sub(1),
            MouseAction::Press(_) | MouseAction::Move(_) => {}
        }
    }
}

impl GhosttyCore {
    pub(super) fn encode_input(&mut self, input: Input) -> Result<Vec<u8>, UnsafePaste> {
        Ok(match input {
            Input::Key(press) => self.encode_key(&press),
            Input::Text(text) => without_control_characters(&text).into_bytes(),
            Input::Mouse(event) => self.encode_mouse(event),
            Input::Paste { text, confirmed } => return self.encode_paste(text, confirmed),
            Input::Focus(focused) => self.encode_focus(focused),
        })
    }

    fn encode_key(&mut self, press: &KeyPress) -> Vec<u8> {
        if self.uses_plain_keys()
            && let Some(sequence) = word_key(press)
        {
            return sequence.to_vec();
        }
        let terminal = self.terminal.raw();
        self.encoders()
            .map(|encoders| encoders.encode_key(terminal, press))
            .unwrap_or_default()
    }

    fn uses_plain_keys(&self) -> bool {
        self.get(terminal_data::KEYBOARD_FLAGS, 0_u8) == Some(0)
    }

    fn encode_mouse(&mut self, event: MouseEvent) -> Vec<u8> {
        if let Some(arrow) = self.arrow_for_wheel(event.action) {
            let press = KeyPress {
                key: arrow,
                typed: None,
                modifiers: Modifiers::default(),
                repeated: false,
            };
            return self.encode_key(&press).repeat(WHEEL_LINES);
        }
        let (terminal, size) = (self.terminal.raw(), self.size);
        self.encoders()
            .map(|encoders| encoders.encode_mouse(terminal, size, event))
            .unwrap_or_default()
    }

    fn arrow_for_wheel(&self, action: MouseAction) -> Option<Key> {
        let arrow = match action {
            MouseAction::Press(MouseButton::WheelUp) => Key::Up,
            MouseAction::Press(MouseButton::WheelDown) => Key::Down,
            _ => return None,
        };
        let modes = self.modes();
        let sends_arrows =
            modes.full_screen && !modes.takes_mouse && self.mode(sys::MODE_WHEEL_SENDS_ARROWS);
        sends_arrows.then_some(arrow)
    }

    fn encode_paste(&mut self, text: String, confirmed: bool) -> Result<Vec<u8>, UnsafePaste> {
        let bracketed = self.mode(sys::MODE_BRACKETED_PASTE);
        let has_no_risk = unsafe { sys::ghostty_paste_is_safe(text.as_ptr().cast(), text.len()) };
        let stays_in_brackets = bracketed && !text.contains(BRACKETED_PASTE_END);
        if !confirmed && !has_no_risk && !stays_in_brackets {
            return Err(UnsafePaste);
        }
        let mut text = text.into_bytes();
        Ok(to_vec(|buffer, len, written| unsafe {
            sys::ghostty_paste_encode(
                text.as_mut_ptr().cast(),
                text.len(),
                bracketed,
                buffer,
                len,
                written,
            )
        }))
    }

    fn encode_focus(&self, focused: bool) -> Vec<u8> {
        if !self.mode(sys::MODE_FOCUS) {
            return Vec::new();
        }
        let event = if focused {
            sys::FOCUS_GAINED
        } else {
            sys::FOCUS_LOST
        };
        to_vec(|buffer, len, written| unsafe {
            sys::ghostty_focus_encode(event, buffer, len, written)
        })
    }

    fn encoders(&mut self) -> Option<&mut Encoders> {
        if self.encoders.is_none() {
            self.encoders = Encoders::new().ok();
        }
        self.encoders.as_mut()
    }
}

pub(super) fn to_vec(mut encode: impl FnMut(*mut u8, usize, *mut usize) -> sys::Code) -> Vec<u8> {
    let mut bytes = vec![0; USUAL_SEQUENCE_BYTES];
    let mut written = 0;
    let mut code = encode(bytes.as_mut_ptr(), bytes.len(), &raw mut written);
    if code == sys::OUT_OF_SPACE {
        bytes.resize(written, 0);
        code = encode(bytes.as_mut_ptr(), bytes.len(), &raw mut written);
    }
    bytes.truncate(if code == sys::SUCCESS { written } else { 0 });
    bytes
}

fn word_key(press: &KeyPress) -> Option<&'static [u8]> {
    let only_option = Modifiers {
        option: true,
        ..Modifiers::default()
    };
    if press.modifiers != only_option {
        return None;
    }
    match press.key {
        Key::Left => Some(b"\x1bb"),
        Key::Right => Some(b"\x1bf"),
        Key::Backspace => Some(b"\x1b\x7f"),
        Key::Delete => Some(b"\x1bd"),
        _ => None,
    }
}

fn typed_text(press: &KeyPress) -> String {
    let Key::Character(character) = press.key else {
        return String::new();
    };
    if press.modifiers.control {
        return character.to_string();
    }
    match &press.typed {
        Some(typed) => without_control_characters(typed),
        None => without_control_characters(&character.to_string()),
    }
}

fn without_control_characters(text: &str) -> String {
    text.chars()
        .filter(|character| !character.is_control())
        .collect()
}

fn library_modifiers(modifiers: Modifiers) -> u16 {
    let flag = |held: bool, flag: u16| if held { flag } else { 0 };
    flag(modifiers.shift, modifier::SHIFT)
        | flag(modifiers.control, modifier::CONTROL)
        | flag(modifiers.option, modifier::ALT)
}

fn library_button(button: MouseButton) -> c_int {
    match button {
        MouseButton::Left => mouse::LEFT,
        MouseButton::Right => mouse::RIGHT,
        MouseButton::Middle => mouse::MIDDLE,
        MouseButton::WheelUp => mouse::WHEEL_UP,
        MouseButton::WheelDown => mouse::WHEEL_DOWN,
        MouseButton::WheelLeft => mouse::WHEEL_LEFT,
        MouseButton::WheelRight => mouse::WHEEL_RIGHT,
    }
}

fn library_key(key: Key) -> (c_int, u32) {
    let code = match key {
        Key::Character(character) => return (character_key(character), u32::from(character)),
        Key::Enter => key::ENTER,
        Key::Tab => key::TAB,
        Key::Escape => key::ESCAPE,
        Key::Backspace => key::BACKSPACE,
        Key::Delete => key::DELETE,
        Key::Insert => key::INSERT,
        Key::Home => key::HOME,
        Key::End => key::END,
        Key::PageUp => key::PAGE_UP,
        Key::PageDown => key::PAGE_DOWN,
        Key::Up => key::UP,
        Key::Down => key::DOWN,
        Key::Left => key::LEFT,
        Key::Right => key::RIGHT,
        Key::Function(number @ 1..=key::LAST_FUNCTION) => key::F1 + c_int::from(number) - 1,
        Key::Function(_) => key::UNIDENTIFIED,
    };
    (code, 0)
}

fn character_key(character: char) -> c_int {
    let from = |first: c_int, start: u8, character: char| {
        first + c_int::try_from(u32::from(character) - u32::from(start)).unwrap_or(0)
    };
    match character.to_ascii_lowercase() {
        letter @ 'a'..='z' => from(key::A, b'a', letter),
        digit @ '0'..='9' => from(key::DIGIT_0, b'0', digit),
        ' ' => key::SPACE,
        '`' => key::BACKQUOTE,
        '\\' => key::BACKSLASH,
        '[' => key::BRACKET_LEFT,
        ']' => key::BRACKET_RIGHT,
        ',' => key::COMMA,
        '=' => key::EQUAL,
        '-' => key::MINUS,
        '.' => key::PERIOD,
        '\'' => key::QUOTE,
        ';' => key::SEMICOLON,
        '/' => key::SLASH,
        _ => key::UNIDENTIFIED,
    }
}
