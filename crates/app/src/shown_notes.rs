use std::collections::BTreeSet;

use gpui::{App, Global};
use tako_platform::shown_once;

#[derive(Default)]
struct ShownNotes {
    in_this_run: BTreeSet<String>,
    lasts: bool,
}

impl Global for ShownNotes {}

pub fn keep_on_this_mac(cx: &mut App) {
    cx.default_global::<ShownNotes>().lasts = true;
}

pub fn was_shown(note: &str, cx: &App) -> bool {
    cx.try_global::<ShownNotes>().is_some_and(|shown| {
        shown.in_this_run.contains(note) || (shown.lasts && shown_once::was_shown(note))
    })
}

pub fn remember(note: String, cx: &mut App) {
    let shown = cx.default_global::<ShownNotes>();
    if shown.lasts {
        shown_once::remember(&note);
    }
    shown.in_this_run.insert(note);
}
