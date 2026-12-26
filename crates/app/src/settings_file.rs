use std::path::{Path, PathBuf};

use gpui::{App, Global};

const NAME: &str = "settings.yaml";

struct SettingsFile(PathBuf);

impl Global for SettingsFile {}

pub fn is_in(home: &Path, cx: &mut App) {
    cx.set_global(SettingsFile(home.join(NAME)));
}

pub fn open(cx: &App) {
    if let Some(file) = cx.try_global::<SettingsFile>() {
        cx.open_with_system(&file.0);
    }
}
