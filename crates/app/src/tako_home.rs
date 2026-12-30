use std::path::{Path, PathBuf};

use gpui::{App, Global};

pub mod sizes;

const SETTINGS_FILE: &str = "settings.yaml";
const AGENTS_FOLDER: &str = "agents";

struct TakoHome(PathBuf);

impl Global for TakoHome {}

pub fn is_in(home: PathBuf, cx: &mut App) {
    cx.set_global(TakoHome(home));
}

pub fn folder(cx: &App) -> Option<&Path> {
    cx.try_global::<TakoHome>().map(|home| home.0.as_path())
}

pub fn open_settings_file(cx: &App) {
    if let Some(home) = folder(cx) {
        cx.open_with_system(&home.join(SETTINGS_FILE));
    }
}

pub fn show_your_agents(cx: &App) {
    if let Some(home) = folder(cx) {
        cx.open_with_system(&home.join(AGENTS_FOLDER));
    }
}

pub fn show_in_finder(cx: &App) {
    if let Some(home) = folder(cx) {
        cx.reveal_path(home);
    }
}
