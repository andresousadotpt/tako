use std::collections::BTreeMap;

use gpui::Context;
use serde_json::{Map, Value, json};
use tako_crash::CrashReports;
use tako_protocol::storage::{
    FileError, KeyPath, SettingsChanged, SettingsGetResult, SettingsSetParams,
};
use tako_protocol::syntax_themes;
use tako_protocol::{CallError, code};

use super::Connection;
use crate::appearance::{self, Appearance};
use crate::editor::ghost_prediction::setting as ghost_setting;
use crate::editor::language_server::completion::setting::{self as completion, CompletionSetting};
use crate::editor::language_server::line_details::setting as detail_setting;
use crate::flash_round;
use crate::menu_bar;
use crate::menus;
use crate::shortcut;
use crate::theme::syntax::{self, Picked};
use crate::theme::{
    self,
    fonts::{Fonts, MONO_FONT_SETTING, UI_FONT_SETTING},
};

const YOUR_MODEL: &str = "model";
pub const KNOWLEDGE_LIBRARY: &str = "knowledge_library";
pub const SEARCH_BY_MEANING: &str = "search_by_meaning";

const SETTINGS_THE_APP_USES: [&str; 17] = [
    "default_loop",
    "learning_dial",
    appearance::SETTING,
    UI_FONT_SETTING,
    MONO_FONT_SETTING,
    syntax_themes::SETTING,
    shortcut::SETTING,
    YOUR_MODEL,
    completion::SETTING,
    ghost_setting::SETTING,
    flash_round::SETTING,
    menu_bar::setting::SETTING,
    detail_setting::INLAY_HINTS,
    detail_setting::SEMANTIC_COLORS,
    CrashReports::KEY,
    KNOWLEDGE_LIBRARY,
    SEARCH_BY_MEANING,
];

#[derive(Default)]
pub struct YourSettings {
    file: Option<SettingsGetResult>,
    not_saved: BTreeMap<KeyPath, String>,
    changes: u64,
}

impl Connection {
    pub fn settings_arrived(&self) -> bool {
        self.settings.file.is_some()
    }

    pub fn settings_file_error(&self) -> Option<&FileError> {
        self.settings.file.as_ref()?.error.as_ref()
    }

    pub fn setting(&self, key: &KeyPath) -> Option<&Value> {
        let values = &self.settings.file.as_ref()?.values;
        key.iter()
            .try_fold(values, |value, name| value.get(name.as_str()))
    }

    pub fn crash_reports(&self) -> Option<CrashReports> {
        let file = self.settings.file.as_ref()?;
        Some(CrashReports::from_settings(&file.values))
    }

    pub fn why_not_saved(&self, key: &KeyPath) -> Option<&str> {
        self.settings.not_saved.get(key).map(String::as_str)
    }

    pub fn save_appearance(&mut self, appearance: Appearance, cx: &mut Context<Connection>) {
        let key = vec![appearance::SETTING.to_string()];
        self.change_setting(key, json!(appearance.setting()), cx);
    }

    pub fn show_inlay_hints(&mut self, is_on: bool, cx: &mut Context<Connection>) {
        let key = vec![detail_setting::INLAY_HINTS.to_string()];
        self.change_setting(key, json!(is_on), cx);
    }

    pub fn change_setting(&mut self, key: KeyPath, value: Value, cx: &mut Context<Connection>) {
        let shown = self.setting(&key).cloned().unwrap_or(Value::Null);
        self.settings.changes += 1;
        self.settings.not_saved.remove(&key);
        if let Some(file) = &mut self.settings.file {
            put(&mut file.values, &key, value.clone());
            let values = file.values.clone();
            self.use_settings(&values, cx);
        }
        let params = SettingsSetParams {
            key: key.clone(),
            value,
            shown,
        };
        let saving = self.call(cx, move |takod| takod.set_setting(&params));
        cx.spawn(async move |this, cx| {
            if let Err(error) = saving.await {
                this.update(cx, |connection, cx| {
                    connection.setting_not_saved(key, &error, cx)
                })
                .ok();
            }
        })
        .detach();
    }

    fn setting_not_saved(&mut self, key: KeyPath, error: &CallError, cx: &mut Context<Connection>) {
        let changed_in_the_file =
            matches!(error, CallError::Rpc(error) if error.code == code::SETTINGS_CONFLICT);
        if !changed_in_the_file {
            self.settings.not_saved.insert(key, error.to_string());
        }
        self.load_settings(cx);
        cx.notify();
    }

    pub(super) fn load_settings(&mut self, cx: &mut Context<Connection>) {
        let changes = self.settings.changes;
        let loading = self.call(cx, |takod| takod.get_settings());
        cx.spawn(async move |this, cx| {
            let Ok(file) = loading.await else {
                return;
            };
            this.update(cx, |connection, cx| {
                if connection.settings.changes == changes {
                    connection.use_settings(&file.values, cx);
                    connection.settings.file = Some(file);
                } else {
                    connection.load_settings(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn settings_changed(
        &mut self,
        changed: &SettingsChanged,
        cx: &mut Context<Connection>,
    ) {
        self.settings
            .not_saved
            .retain(|key, _| !changed.keys.contains(key));
        if self.settings_file_error().is_some() || touches_the_app(changed) {
            self.load_settings(cx);
        }
    }

    fn use_settings(&mut self, values: &Value, cx: &mut Context<Connection>) {
        let chosen = values.get(appearance::SETTING).unwrap_or(&Value::Null);
        appearance::choose(Appearance::from_setting(chosen), cx);
        theme::choose_fonts(Fonts::from_settings(values), cx);
        self.loading_syntax_themes = syntax::load(Picked::from_settings(values), cx);
        menus::set(cx);
        shortcut::use_setting(values.get(shortcut::SETTING), cx);
        self.completion_setting = CompletionSetting::from_setting(values.get(completion::SETTING));
        self.predicts_lines = ghost_setting::is_on(values.get(ghost_setting::SETTING));
        let is_on = |name| detail_setting::is_on(name, values.get(name));
        self.shows_inlay_hints = is_on(detail_setting::INLAY_HINTS);
        self.shows_semantic_colors = is_on(detail_setting::SEMANTIC_COLORS);
        self.your_model = values
            .get(YOUR_MODEL)
            .and_then(|model| serde_json::from_value(model.clone()).ok());
        cx.notify();
    }
}

fn touches_the_app(changed: &SettingsChanged) -> bool {
    changed.keys.is_empty()
        || changed.keys.iter().any(|key| {
            key.first()
                .is_some_and(|name| SETTINGS_THE_APP_USES.contains(&name.as_str()))
        })
}

fn put(values: &mut Value, key: &[String], value: Value) {
    let Some((name, rest)) = key.split_first() else {
        *values = value;
        return;
    };
    if !values.is_object() {
        *values = Value::Object(Map::new());
    }
    put(&mut values[name.as_str()], rest, value);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(names: &[&str]) -> KeyPath {
        names.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn a_value_goes_where_its_key_says_and_the_rest_stays() {
        let mut values = json!({"appearance": "dark", "syntax_theme": {"light": "tako"}});
        put(
            &mut values,
            &key(&["syntax_theme", "dark"]),
            json!("GitHub Dark"),
        );
        put(&mut values, &key(&["inlay_hints"]), json!(true));
        let expected = json!({
            "appearance": "dark",
            "syntax_theme": {"light": "tako", "dark": "GitHub Dark"},
            "inlay_hints": true,
        });
        assert_eq!(values, expected);
    }

    #[test]
    fn a_plain_value_in_the_way_gives_way() {
        let mut values = json!({"syntax_theme": "GitHub"});
        put(&mut values, &key(&["syntax_theme", "light"]), json!("tako"));
        assert_eq!(values, json!({"syntax_theme": {"light": "tako"}}));
    }
}
