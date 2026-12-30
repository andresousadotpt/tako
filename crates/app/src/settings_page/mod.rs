use gpui::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, KeystrokeEvent,
    OperatingSystem, SharedString, Subscription, Window,
};
use gpui_component::input::{InputEvent, InputState};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde_json::{Value, json};
use tako_protocol::ask::{ErrorSource, ShownError};
use tako_protocol::storage::{FileError, KeyPath};

use crate::agent_catalog::OpenTheCatalog;
use crate::connection::Connection;
use crate::install_cli::{self, InstallError};
use crate::labels::in_your_time;
use crate::link_state::LinkState;
use crate::session_view::AskAnAgent;
use crate::settings_page::agents::{SignIn, YourAgents};
use crate::settings_page::library::KnowledgeLibrary;
use crate::settings_page::menu::{ChoiceMenu, MenuEvent, MenuKind};
use crate::settings_page::reset::ResetLearnerModel;
use crate::settings_page::sections::Section;
use crate::settings_page::tokens::TokensThisWeek;
use crate::settings_page::values::{Choice, FontPicker, Picker};
use crate::settings_page::your_mac::YourMac;
use crate::shortcut::{
    self,
    keys::{self, Keys, Setting},
};
use crate::theme::fonts;

pub mod agents;
pub mod labels;
mod library;
pub mod menu;
mod parts;
pub mod pictures;
mod privacy;
mod reset;
pub mod rows;
pub mod sections;
mod tokens;
pub mod values;
mod view;
mod your_mac;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MenuOf {
    Font(FontPicker),
    Shortcut,
}

#[derive(Debug, Clone, PartialEq)]
enum Pick {
    Value(Value),
    RecordAShortcut,
}

struct OpenMenu {
    of: MenuOf,
    picks: Vec<Pick>,
    view: Entity<ChoiceMenu>,
    focus_before: Option<FocusHandle>,
    _events: Subscription,
}

struct Recording {
    _keys: Subscription,
    _window: Subscription,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum TakoCommand {
    NotThere,
    Installing,
    Installed,
    Failed(String),
}

pub struct SettingsPage {
    connection: Entity<Connection>,
    section: Section,
    search: Entity<InputState>,
    menu: Option<OpenMenu>,
    recording: Option<Recording>,
    tako_command: TakoCommand,
    ask_error: Option<String>,
    your_mac: YourMac,
    library: Entity<KnowledgeLibrary>,
    agents: Entity<YourAgents>,
    tokens: Entity<TokensThisWeek>,
    reset: Entity<ResetLearnerModel>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<AskAnAgent> for SettingsPage {}
impl EventEmitter<OpenTheCatalog> for SettingsPage {}
impl EventEmitter<SignIn> for SettingsPage {}

impl SettingsPage {
    pub fn new(
        connection: Entity<Connection>,
        window: &mut Window,
        cx: &mut Context<SettingsPage>,
    ) -> SettingsPage {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(labels::SEARCH_SETTINGS));
        let library = cx.new(|cx| KnowledgeLibrary::new(connection.clone(), window, cx));
        let agents = cx.new(|cx| YourAgents::new(connection.clone(), cx));
        let tokens = cx.new(|cx| TokensThisWeek::new(connection.clone(), cx));
        let reset = cx.new(|cx| ResetLearnerModel::new(connection.clone(), cx));
        let subscriptions = vec![
            cx.subscribe(&reset, |_, _, ask: &AskAnAgent, cx| cx.emit(ask.clone())),
            cx.observe(&reset, |_, _, cx| cx.notify()),
            cx.subscribe(&agents, |_, _, to: &SignIn, cx| cx.emit(to.clone())),
            cx.subscribe(&library, |_, _, ask: &AskAnAgent, cx| cx.emit(ask.clone())),
            cx.observe(&connection, |page, _, cx| {
                if page.recording.is_some() {
                    shortcut::let_go_while_you_record(cx);
                }
                page.ask_takod_about_your_mac(cx);
                cx.notify();
            }),
            cx.on_release(|page, cx| page.stop_recording(cx)),
            cx.observe_window_activation(window, |page, window, cx| {
                if window.is_window_active() {
                    page.came_back_to_tako(cx);
                }
            }),
            cx.subscribe(&search, |page, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    page.look_at_what_shows(cx);
                    cx.notify();
                }
            }),
        ];
        SettingsPage {
            connection,
            section: Section::General,
            search,
            menu: None,
            recording: None,
            tako_command: TakoCommand::NotThere,
            ask_error: None,
            your_mac: YourMac::default(),
            library,
            agents,
            tokens,
            reset,
            _subscriptions: subscriptions,
        }
    }

    pub fn show(
        &mut self,
        section: Option<Section>,
        window: &mut Window,
        cx: &mut Context<SettingsPage>,
    ) {
        if self.tako_command != TakoCommand::Installing {
            self.tako_command = if install_cli::is_installed(cx) {
                TakoCommand::Installed
            } else {
                TakoCommand::NotThere
            };
        }
        if let Some(section) = section {
            self.pick_section(section, window, cx);
        }
        self.look_at_what_shows(cx);
        cx.notify();
    }

    pub fn reset_question(&self) -> &Entity<ResetLearnerModel> {
        &self.reset
    }

    pub fn leave(&mut self, cx: &mut Context<SettingsPage>) {
        self.menu = None;
        self.forget_your_mac();
        self.reset.update(cx, |reset, _| reset.forget());
        self.library.update(cx, |library, cx| library.close(cx));
        self.agents.update(cx, |agents, _| agents.close());
        self.tokens.update(cx, |tokens, _| tokens.close());
        self.stop_recording(cx);
        cx.notify();
    }

    pub fn pick_section(
        &mut self,
        section: Section,
        window: &mut Window,
        cx: &mut Context<SettingsPage>,
    ) {
        self.section = section;
        self.search
            .update(cx, |search, cx| search.set_value("", window, cx));
        self.look_at_what_shows(cx);
        cx.notify();
    }

    fn look_at_what_shows(&mut self, cx: &mut Context<SettingsPage>) {
        let query = self.query(cx);
        let shows = if query.is_empty() {
            self.section == Section::PrivacyAndData
        } else {
            rows::matching(&query)
                .iter()
                .any(|row| row.section == Section::PrivacyAndData)
        };
        if shows {
            self.look_at_your_mac(cx);
        }
        if self.section == Section::KnowledgeLibrary {
            self.library.update(cx, |library, cx| library.open(cx));
        }
        if self.section == Section::AgentsAndModels {
            self.agents.update(cx, |agents, cx| agents.open(cx));
            self.tokens.update(cx, |tokens, cx| tokens.open(cx));
        }
    }

    #[cfg(test)]
    pub fn ask_to_remove(&mut self, agent: &str, cx: &mut Context<SettingsPage>) {
        self.agents
            .update(cx, |agents, cx| agents.ask_to_remove(agent.to_string(), cx));
    }

    #[cfg(test)]
    pub fn focus_the_search(&mut self, window: &mut Window, cx: &mut Context<SettingsPage>) {
        self.search.focus_handle(cx).focus(window, cx);
    }

    #[cfg(test)]
    pub fn show_a_folder_too_big_to_link(&mut self, cx: &mut Context<SettingsPage>) {
        self.library
            .update(cx, |library, cx| library.link_your_home(cx));
    }

    #[cfg(test)]
    pub fn search_the_library_for(
        &mut self,
        text: &'static str,
        window: &mut Window,
        cx: &mut Context<SettingsPage>,
    ) {
        self.library
            .update(cx, |library, cx| library.search_for(text, window, cx));
    }

    #[cfg(test)]
    pub fn search_for(
        &mut self,
        text: &'static str,
        window: &mut Window,
        cx: &mut Context<SettingsPage>,
    ) {
        self.search
            .update(cx, |search, cx| search.set_value(text, window, cx));
    }

    fn query(&self, cx: &Context<SettingsPage>) -> String {
        self.search.read(cx).value().trim().to_string()
    }

    fn can_change(&self, cx: &Context<SettingsPage>) -> bool {
        let connection = self.connection.read(cx);
        connection.state() == LinkState::Connected
            && connection.settings_arrived()
            && connection.settings_file_error().is_none()
    }

    pub fn change(&self, key: KeyPath, value: Value, cx: &mut Context<SettingsPage>) {
        self.connection.update(cx, |connection, cx| {
            connection.change_setting(key, value, cx)
        });
    }

    fn pick(&self, picker: Picker, place: usize, cx: &mut Context<SettingsPage>) {
        if let Some(Choice { value, .. }) = picker.choices(cx).into_iter().nth(place) {
            self.change(picker.key(), value, cx);
        }
    }

    pub fn open_font_menu(
        &mut self,
        picker: FontPicker,
        window: &mut Window,
        cx: &mut Context<SettingsPage>,
    ) {
        let value = self.connection.read(cx).setting(&picker.key()).cloned();
        let shown = picker.shown(value.as_ref(), cx).now;
        let names = fonts::to_pick_from(cx);
        let picked = names.iter().position(|name| *name == shown.as_ref());
        let (labels, picks) = names
            .into_iter()
            .map(|name| (SharedString::from(name.clone()), Pick::Value(json!(name))))
            .unzip();
        let of = MenuOf::Font(picker);
        self.open_menu(of, labels, picks, picked, window, cx);
    }

    pub fn open_shortcut_menu(&mut self, window: &mut Window, cx: &mut Context<SettingsPage>) {
        let mut choices: Vec<(SharedString, Pick)> = Vec::new();
        let now = self.shortcut_setting(cx);
        for setting in [Setting::default(), now.clone()] {
            let Setting::Keys(keys) = &setting else {
                continue;
            };
            let label = SharedString::from(keys.to_string());
            if choices.iter().all(|(other, _)| *other != label) {
                choices.push((label, Pick::Value(json!(self.name_of(&setting, cx)))));
            }
        }
        choices.push((labels::RECORD_A_SHORTCUT.into(), Pick::RecordAShortcut));
        choices.push((labels::OFF.into(), Pick::Value(json!(keys::OFF))));
        let shown = shortcut_label(&now);
        let picked = choices.iter().position(|(label, _)| *label == shown);
        let (labels, picks) = choices.into_iter().unzip();
        self.open_menu(MenuOf::Shortcut, labels, picks, picked, window, cx);
    }

    fn name_of(&self, setting: &Setting, cx: &Context<SettingsPage>) -> String {
        let in_the_file = self
            .connection
            .read(cx)
            .setting(&shortcut_key())
            .and_then(Value::as_str);
        match in_the_file {
            Some(name) if *setting != Setting::default() => name.to_string(),
            _ => keys::DEFAULT.to_string(),
        }
    }

    fn shortcut_setting(&self, cx: &Context<SettingsPage>) -> Setting {
        let value = self.connection.read(cx).setting(&shortcut_key());
        Setting::read(value).unwrap_or_default()
    }

    fn open_menu(
        &mut self,
        of: MenuOf,
        labels: Vec<SharedString>,
        picks: Vec<Pick>,
        picked: Option<usize>,
        window: &mut Window,
        cx: &mut Context<SettingsPage>,
    ) {
        let focus_before = window.focused(cx);
        let kind = match of {
            MenuOf::Font(_) => MenuKind::Fonts,
            MenuOf::Shortcut => MenuKind::Plain,
        };
        let view = cx.new(|cx| ChoiceMenu::new(labels, picked, kind, window, cx));
        view.focus_handle(cx).focus(window, cx);
        let events = cx.subscribe_in(&view, window, |page, _, event, window, cx| match event {
            MenuEvent::Picked(choice) => page.picked(*choice, window, cx),
            MenuEvent::Closed => page.close_menu(window, cx),
        });
        self.menu = Some(OpenMenu {
            of,
            picks,
            view,
            focus_before,
            _events: events,
        });
        cx.notify();
    }

    fn close_menu(&mut self, window: &mut Window, cx: &mut Context<SettingsPage>) {
        let Some(menu) = self.menu.take() else {
            return;
        };
        if let Some(before) = &menu.focus_before {
            before.focus(window, cx);
        }
        cx.notify();
    }

    fn picked(&mut self, choice: usize, window: &mut Window, cx: &mut Context<SettingsPage>) {
        let picked = self
            .menu
            .as_ref()
            .and_then(|menu| Some((menu.of, menu.picks.get(choice)?.clone())));
        self.close_menu(window, cx);
        match picked {
            Some((MenuOf::Font(picker), Pick::Value(value))) => {
                self.change(picker.key(), value, cx)
            }
            Some((MenuOf::Shortcut, Pick::Value(value))) => self.change(shortcut_key(), value, cx),
            Some((_, Pick::RecordAShortcut)) => self.record_a_shortcut(window, cx),
            None => {}
        }
    }

    pub fn record_a_shortcut(&mut self, window: &mut Window, cx: &mut Context<SettingsPage>) {
        shortcut::let_go_while_you_record(cx);
        let page = cx.weak_entity();
        let keys = cx.intercept_keystrokes(move |event, _, cx| {
            cx.stop_propagation();
            page.update(cx, |page, cx| page.key_pressed(event, cx)).ok();
        });
        let away = cx.observe_window_activation(window, |page, window, cx| {
            if !window.is_window_active() {
                page.cancel_recording(cx);
            }
        });
        self.recording = Some(Recording {
            _keys: keys,
            _window: away,
        });
        cx.notify();
    }

    fn key_pressed(&mut self, event: &KeystrokeEvent, cx: &mut Context<SettingsPage>) {
        let keystroke = &event.keystroke;
        if keystroke.key == "escape" && !keystroke.modifiers.modified() {
            return self.cancel_recording(cx);
        }
        if Keys::pressed(keystroke).is_some() {
            self.recording = None;
            let name = keystroke.unparse(OperatingSystem::Mac);
            self.change(shortcut_key(), json!(name), cx);
        }
    }

    fn stop_recording(&mut self, cx: &mut App) {
        if self.recording.take().is_some() {
            let value = self.connection.read(cx).setting(&shortcut_key()).cloned();
            shortcut::use_setting(value.as_ref(), cx);
        }
    }

    fn cancel_recording(&mut self, cx: &mut Context<SettingsPage>) {
        self.stop_recording(cx);
        cx.notify();
    }

    pub fn install_the_tako_command(&mut self, cx: &mut Context<SettingsPage>) {
        self.tako_command = TakoCommand::Installing;
        let installing = install_cli::install_in_background(cx);
        cx.spawn(async move |page, cx| {
            let installed = installing.await;
            page.update(cx, |page, cx| {
                page.tako_command = match installed {
                    Ok(_) => TakoCommand::Installed,
                    Err(InstallError::Canceled) => TakoCommand::NotThere,
                    Err(InstallError::NotInBundle) => {
                        TakoCommand::Failed(labels::NOT_IN_THE_APP.to_string())
                    }
                    Err(InstallError::Failed(reason)) => TakoCommand::Failed(reason),
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub fn set_ask_error(
        &mut self,
        error: Option<&(ErrorSource, String)>,
        cx: &mut Context<SettingsPage>,
    ) {
        let about_the_library = error
            .filter(|(source, _)| *source == ErrorSource::Index)
            .map(|(_, reason)| reason.clone());
        self.library.update(cx, |library, cx| {
            library.set_ask_error(about_the_library, cx)
        });
        self.reset
            .update(cx, |reset, cx| reset.set_ask_error(error, cx));
        let file = self.connection.read(cx).settings_file_error();
        let is_about_the_file = |source: &ErrorSource| matches!((source, file), (ErrorSource::File { path }, Some(error)) if *path == error.path);
        self.ask_error = error
            .filter(|(source, _)| is_about_the_file(source))
            .map(|(_, reason)| reason.clone());
        cx.notify();
    }

    fn ask_about_the_file(&self, error: &FileError, cx: &mut Context<SettingsPage>) {
        cx.emit(AskAnAgent {
            source: ErrorSource::File {
                path: error.path.clone(),
            },
            shown: ShownError {
                message: labels::CANT_READ_THE_FILE.to_string(),
                output: labels::place_and_reason(error.line, &error.message),
                at: in_your_time(&Timestamp::now().to_string(), &TimeZone::system()),
            },
            folder: None,
        });
    }
}

fn shortcut_key() -> KeyPath {
    vec![shortcut::SETTING.to_string()]
}

fn shortcut_label(setting: &Setting) -> SharedString {
    match setting {
        Setting::Keys(keys) => keys.to_string().into(),
        Setting::Off => labels::OFF.into(),
    }
}
