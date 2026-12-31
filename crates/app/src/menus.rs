use gpui::{App, Menu, MenuItem, SystemMenuType};

use crate::actions::{
    CloseWindow, InstallCli, NewNote, NewSession, OpenSettings, Quit, ToggleCommandPalette,
    UseDarkAppearance, UseLightAppearance, UseSameAppearanceAsMacOs,
};
use crate::appearance::{self, Appearance};
use crate::labels;

pub fn set(cx: &mut App) {
    let chosen = appearance::chosen(cx);
    cx.set_menus([
        Menu::new("tako").items([
            MenuItem::action("Settings…", OpenSettings),
            MenuItem::separator(),
            MenuItem::action("Install CLI", InstallCli),
            MenuItem::separator(),
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action("Quit tako", Quit),
        ]),
        Menu::new("File").items([
            MenuItem::action("New Session", NewSession),
            MenuItem::action("New Note", NewNote),
            MenuItem::action("Close Window", CloseWindow),
        ]),
        Menu::new("View").items([
            MenuItem::action(labels::COMMAND_PALETTE, ToggleCommandPalette),
            MenuItem::submenu(
                Menu::new("Appearance").items([
                    MenuItem::action("Same as macOS", UseSameAppearanceAsMacOs)
                        .checked(chosen == Appearance::SameAsMacOs),
                    MenuItem::action("Light", UseLightAppearance)
                        .checked(chosen == Appearance::Light),
                    MenuItem::action("Dark", UseDarkAppearance).checked(chosen == Appearance::Dark),
                ]),
            ),
        ]),
    ]);
}
