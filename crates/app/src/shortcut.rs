use gpui::{App, DisplayId, Global, Window};
use serde_json::Value;

use crate::shortcut::host::{Host, Refusal};
use crate::shortcut::keys::{Keys, Setting};
use crate::{labels, shell};

#[cfg(test)]
pub mod fake;
pub mod host;
pub mod keys;

pub const SETTING: &str = "open_from_any_app";

#[derive(Debug, Clone, PartialEq, Eq)]
enum State {
    NotAsked,
    Off,
    Held(Keys),
    Refused(Keys, Refusal),
}

struct OpenFromAnyApp {
    host: Box<dyn Host>,
    state: State,
}

impl Global for OpenFromAnyApp {}

impl OpenFromAnyApp {
    fn use_setting(&mut self, setting: Setting) {
        if let (State::Held(held), Setting::Keys(keys)) = (&self.state, &setting)
            && held == keys
        {
            return;
        }
        if let State::Held(held) = &self.state {
            self.host.unregister(held.hotkey);
        }
        self.state = match setting {
            Setting::Off => State::Off,
            Setting::Keys(keys) => match self.host.register(keys.hotkey) {
                Ok(()) => State::Held(keys),
                Err(refusal) => State::Refused(keys, refusal),
            },
        };
    }
}

pub fn start(host: impl Host + 'static, cx: &mut App) {
    cx.set_global(OpenFromAnyApp {
        host: Box::new(host),
        state: State::NotAsked,
    });
}

pub fn use_setting(value: Option<&Value>, cx: &mut App) {
    if !cx.has_global::<OpenFromAnyApp>() {
        return;
    }
    let setting = Setting::read(value).unwrap_or_else(|_| {
        tracing::warn!(?value, "tako can't read {SETTING}, so it uses the default");
        Setting::default()
    });
    cx.global_mut::<OpenFromAnyApp>().use_setting(setting);
}

pub fn use_the_default_until_settings_arrive(cx: &mut App) {
    if shortcut(cx).is_some_and(|shortcut| shortcut.state == State::NotAsked) {
        use_setting(None, cx);
    }
}

pub fn pressed(id: u32, cx: &mut App) {
    let is_held = shortcut(cx).is_some_and(
        |shortcut| matches!(&shortcut.state, State::Held(keys) if keys.hotkey.id() == id),
    );
    if is_held {
        shell::shortcut_pressed(cx);
    }
}

pub fn why_it_doesnt_work(cx: &App) -> Option<String> {
    match &shortcut(cx)?.state {
        State::Refused(keys, Refusal::AnotherAppHasIt) => Some(labels::another_app_uses(keys)),
        State::Refused(keys, Refusal::MacOs) => Some(labels::macos_refused(keys)),
        State::NotAsked | State::Off | State::Held(_) => None,
    }
}

pub fn what_opens_tako(cx: &App) -> Option<String> {
    match &shortcut(cx)?.state {
        State::Held(keys) => Some(labels::now_opens_tako(keys)),
        State::NotAsked | State::Off | State::Refused(..) => None,
    }
}

pub fn held(cx: &App) -> Option<Keys> {
    match &shortcut(cx)?.state {
        State::Held(keys) => Some(keys.clone()),
        State::NotAsked | State::Off | State::Refused(..) => None,
    }
}

pub fn say_once_what_opens_tako(cx: &App) -> bool {
    let Some(shortcut) = shortcut(cx) else {
        return false;
    };
    let is_new = matches!(shortcut.state, State::Held(_)) && !shortcut.host.said_it_opens_tako();
    if is_new {
        shortcut.host.remember_it_opens_tako();
    }
    is_new
}

pub fn screen_you_type_in(cx: &App) -> Option<DisplayId> {
    shortcut(cx)?.host.screen_you_type_in()
}

pub fn remove_the_macos_shadow(window: &Window, cx: &App) {
    if let Some(shortcut) = shortcut(cx) {
        shortcut.host.remove_the_macos_shadow(window);
    }
}

pub fn let_go_while_you_record(cx: &mut App) {
    if cx.has_global::<OpenFromAnyApp>() {
        cx.global_mut::<OpenFromAnyApp>().use_setting(Setting::Off);
    }
}

fn shortcut(cx: &App) -> Option<&OpenFromAnyApp> {
    cx.try_global::<OpenFromAnyApp>()
}
