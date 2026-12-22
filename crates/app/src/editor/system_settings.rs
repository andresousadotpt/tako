use gpui::{App, Div, InteractiveElement, Stateful, StatefulInteractiveElement};

use crate::editor::labels;
use crate::parts::button::{ButtonKind, button};

const FILES_AND_FOLDERS: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_FilesAndFolders";

pub fn open_system_settings(cx: &App) -> Stateful<Div> {
    let label = labels::OPEN_SYSTEM_SETTINGS;
    button("open-system-settings", label, ButtonKind::Secondary, cx)
        .debug_selector(|| "open-system-settings".to_string())
        .on_click(|_, _, cx| cx.open_url(FILES_AND_FOLDERS))
}
