use std::sync::Arc;

use futures::StreamExt;
use futures::channel::mpsc;
use global_hotkey::hotkey::HotKey;
use global_hotkey::{Error, GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use gpui::{App, DisplayId, Window};
use tako_platform::{screen, shown_once, window_shadow};

use crate::shortcut;

const OPENS_TAKO: &str = "said_that_the_shortcut_opens_tako";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    AnotherAppHasIt,
    MacOs,
}

pub trait Host {
    fn register(&self, hotkey: HotKey) -> Result<(), Refusal>;
    fn unregister(&self, hotkey: HotKey);
    fn said_it_opens_tako(&self) -> bool;
    fn remember_it_opens_tako(&self);
    fn screen_you_type_in(&self) -> Option<DisplayId>;
    fn remove_the_macos_shadow(&self, window: &Window);
}

pub struct Mac {
    manager: Option<GlobalHotKeyManager>,
}

impl Mac {
    pub fn new(cx: &mut App) -> Mac {
        let manager = GlobalHotKeyManager::new()
            .inspect_err(|error| tracing::warn!(%error, "macOS gives tako no shortcuts"))
            .ok();
        forward_presses(cx);
        Mac { manager }
    }
}

impl Host for Mac {
    fn register(&self, hotkey: HotKey) -> Result<(), Refusal> {
        let manager = self.manager.as_ref().ok_or(Refusal::MacOs)?;
        manager.register(hotkey).map_err(|error| {
            tracing::warn!(%error, "tako can't register its shortcut");
            refusal(&error)
        })
    }

    fn unregister(&self, hotkey: HotKey) {
        let released = self
            .manager
            .as_ref()
            .map(|manager| manager.unregister(hotkey));
        if let Some(Err(error)) = released {
            tracing::warn!(%error, "tako can't give its shortcut back");
        }
    }

    fn said_it_opens_tako(&self) -> bool {
        shown_once::was_shown(OPENS_TAKO)
    }

    fn remember_it_opens_tako(&self) {
        shown_once::remember(OPENS_TAKO);
    }

    fn screen_you_type_in(&self) -> Option<DisplayId> {
        screen::you_type_in().map(|screen| DisplayId::new(u64::from(screen)))
    }

    fn remove_the_macos_shadow(&self, window: &Window) {
        window_shadow::remove(window);
    }
}

fn refusal(error: &Error) -> Refusal {
    match error {
        Error::AlreadyRegistered(_) => Refusal::AnotherAppHasIt,
        _ => Refusal::MacOs,
    }
}

fn pressed_shortcut(event: GlobalHotKeyEvent) -> Option<u32> {
    (event.state == HotKeyState::Pressed).then_some(event.id)
}

fn forward_presses(cx: &mut App) {
    let (sender, mut presses) = mpsc::unbounded();
    let sender = Arc::new(sender);
    GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
        if let Some(id) = pressed_shortcut(event) {
            let _ = sender.unbounded_send(id);
        }
    }));
    cx.spawn(async move |cx| {
        while let Some(id) = presses.next().await {
            cx.update(|cx| shortcut::pressed(id, cx));
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use global_hotkey::hotkey::Code;

    use super::*;

    #[test]
    fn only_a_shortcut_that_exists_names_another_app() {
        let hotkey = HotKey::new(None, Code::Space);
        assert_eq!(
            refusal(&Error::AlreadyRegistered(hotkey)),
            Refusal::AnotherAppHasIt
        );
        let invalid = "RegisterEventHotKey failed for Space (OSStatus -9868)";
        assert_eq!(
            refusal(&Error::FailedToRegister(invalid.to_string())),
            Refusal::MacOs
        );
    }

    #[test]
    fn letting_the_shortcut_go_doesnt_count_as_a_press() {
        let event = |state| GlobalHotKeyEvent { id: 7, state };
        assert_eq!(pressed_shortcut(event(HotKeyState::Pressed)), Some(7));
        assert_eq!(pressed_shortcut(event(HotKeyState::Released)), None);
    }
}
