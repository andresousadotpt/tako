use gpui::{App, KeyBinding, actions};

use crate::appearance::{self, Appearance};
use crate::{menus, shell};

actions!(
    tako,
    [
        Quit,
        CloseWindow,
        NewSession,
        StopAllAndQuit,
        InstallCli,
        UseSameAppearanceAsMacOs,
        UseLightAppearance,
        UseDarkAppearance,
    ]
);

pub fn register(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-w", CloseWindow, None),
        KeyBinding::new("cmd-n", NewSession, Some("Workspace")),
    ]);
    cx.on_action(|_: &Quit, cx| shell::quit(cx));
    cx.on_action(|_: &StopAllAndQuit, cx| shell::stop_all_and_quit(cx));
    cx.on_action(|_: &InstallCli, cx| shell::install_cli(cx));
    cx.on_action(|_: &UseSameAppearanceAsMacOs, cx| use_appearance(Appearance::SameAsMacOs, cx));
    cx.on_action(|_: &UseLightAppearance, cx| use_appearance(Appearance::Light, cx));
    cx.on_action(|_: &UseDarkAppearance, cx| use_appearance(Appearance::Dark, cx));
}

fn use_appearance(appearance: Appearance, cx: &mut App) {
    appearance::choose(appearance, cx);
    menus::set(cx);
    shell::connection(cx).update(cx, |connection, cx| {
        connection.save_appearance(appearance, cx)
    });
}
