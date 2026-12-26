use gpui::{
    Anchor, AnyElement, App, Context, Div, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, Stateful, StatefulInteractiveElement, Styled, Window, anchored, deferred, div,
    px,
};
use gpui_component::input::Input;
use gpui_component::{Disableable, Icon, Sizable};
use gpui_kit_assets::IconName;
use serde_json::Value;
use tako_protocol::storage::KeyPath;

use crate::parts::button::{ButtonKind, button, text_button};
use crate::parts::dropdown::{dropdown, dropdown_you_cant_open};
use crate::parts::error_line::{ASK_AN_AGENT, error_box};
use crate::parts::toggle::toggle;
use crate::settings_file;
use crate::settings_page::parts::{
    Note, RowLook, block_heading, card, quiet_text, row, section_row,
};
use crate::settings_page::rows::{self, Block, Control, Row};
use crate::settings_page::sections::Section;
use crate::settings_page::values::{Picker, Shown, Switch};
use crate::settings_page::{
    MenuOf, SettingsPage, TakoCommand, labels, shortcut_key, shortcut_label,
};
use crate::shortcut;
use crate::shortcut::keys::Setting;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const SECTIONS_WIDTH: f32 = 200.;
const WIDEST_CARD: f32 = 892.;
const MENU_GAP: f32 = 3.;
const WINDOW_MARGIN: f32 = 8.;
const MENU_PRIORITY: usize = 200;

impl SettingsPage {
    fn sections(&self, found: Option<&[&'static Row]>, cx: &Context<SettingsPage>) -> Div {
        let is_listed = |section: &Section| match found {
            Some(rows) => rows.iter().any(|row| row.section == *section),
            None => true,
        };
        let rows = Section::ALL
            .into_iter()
            .filter(is_listed)
            .map(|section| self.section_line(section, cx));
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(SECTIONS_WIDTH))
            .child(self.search_field(cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .mt(px(11.))
                    .gap(px(2.))
                    .children(rows),
            )
            .child(div().flex_1())
            .child(settings_file_lines(cx))
    }

    fn section_line(&self, section: Section, cx: &Context<SettingsPage>) -> Stateful<Div> {
        let line = section_row(section, section == self.section, cx);
        if !section.is_built() {
            return line;
        }
        line.on_click(cx.listener(move |page, _, window, cx| {
            page.pick_section(section, window, cx);
        }))
    }

    fn search_field(&self, cx: &App) -> Div {
        let icon = Icon::new(IconName::Search)
            .size(px(12.))
            .text_color(hsla(cx.palette().muted));
        let input = Input::new(&self.search)
            .small()
            .prefix(icon)
            .cleanable(true)
            .text_role(TextRole::Detail, cx);
        div()
            .debug_selector(|| "settings-search".to_string())
            .flex_none()
            .child(Styled::h(input, px(31.)))
    }

    fn content(&self, found: Option<&[&'static Row]>, cx: &Context<SettingsPage>) -> Div {
        let content = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .max_w(px(WIDEST_CARD))
            .gap(px(24.))
            .children(self.broken_file(cx));
        match found {
            Some([]) => content.child(
                quiet_text(labels::no_setting_matches(&self.query(cx)), cx)
                    .debug_selector(|| "no-setting-matches".to_string())
                    .pt(px(8.)),
            ),
            Some(rows) => content.children(self.blocks(rows::by_section(rows), cx)),
            None => content
                .child(
                    div()
                        .text_role(TextRole::SectionTitle, cx)
                        .text_color(hsla(cx.palette().text))
                        .child(self.section.label()),
                )
                .children(self.blocks(rows::of(self.section), cx)),
        }
    }

    fn blocks(&self, blocks: Vec<Block>, cx: &Context<SettingsPage>) -> Vec<Div> {
        blocks
            .into_iter()
            .map(|block| {
                let rows: Vec<AnyElement> =
                    block.rows.iter().map(|row| self.row(row, cx)).collect();
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(block_heading(block.heading, cx))
                    .child(card(rows, cx))
            })
            .collect()
    }

    fn broken_file(&self, cx: &Context<SettingsPage>) -> Option<Div> {
        let error = self.connection.read(cx).settings_file_error()?.clone();
        let why = labels::why_the_file_fails(error.line, &error.message);
        let text = div()
            .flex()
            .flex_col()
            .gap(px(3.))
            .child(
                div()
                    .text_role(TextRole::Button, cx)
                    .child(labels::CANT_READ_THE_FILE),
            )
            .child(div().child(why))
            .children(self.ask_error.clone());
        let ask = button(
            "ask-about-settings",
            ASK_AN_AGENT,
            ButtonKind::Secondary,
            cx,
        )
        .debug_selector(|| "ask-about-settings".to_string())
        .on_click(cx.listener(move |page, _, _, cx| page.ask_about_the_file(&error, cx)));
        let open = button(
            "fix-settings-file",
            labels::OPEN_FILE,
            ButtonKind::Primary,
            cx,
        )
        .on_click(|_, _, cx| settings_file::open(cx));
        let banner = error_box(text, vec![ask, open], cx);
        Some(banner.debug_selector(|| "settings-file-broken".to_string()))
    }

    fn row(&self, row: &'static Row, cx: &Context<SettingsPage>) -> AnyElement {
        match row.control {
            Control::Pick(picker) => {
                let (dropdown, note) = self.picker(picker, cx);
                self.setting_row(row, row.detail, note, dropdown, cx)
            }
            Control::PickForLightAndDark { light, dark } => {
                let (light, light_note) = self.picker(light, cx);
                let (dark, dark_note) = self.picker(dark, cx);
                let both = div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_2()
                    .child(self.label(labels::LIGHT, cx))
                    .child(light)
                    .child(self.label(labels::DARK, cx).ml_2())
                    .child(dark);
                self.setting_row(row, row.detail, light_note.or(dark_note), both, cx)
            }
            Control::Switch(switch) => {
                let (control, note) = self.switch(switch, cx);
                self.setting_row(row, row.detail, note, control, cx)
            }
            Control::Shortcut => self.shortcut_row(row, cx),
            Control::TakoCommand => self.tako_command_row(row, cx),
        }
    }

    fn label(&self, text: &'static str, cx: &Context<SettingsPage>) -> Div {
        let label = quiet_text(text, cx);
        if self.can_change(cx) {
            label
        } else {
            label.text_color(hsla(cx.palette().faint))
        }
    }

    fn setting_row(
        &self,
        row_: &'static Row,
        detail: &str,
        note: Option<Note>,
        control: impl IntoElement,
        cx: &Context<SettingsPage>,
    ) -> AnyElement {
        let look = RowLook {
            row: row_,
            detail,
            note,
            is_off: !self.can_change(cx),
        };
        row(look, control, cx)
    }

    fn value<'a>(&self, key: &KeyPath, cx: &'a App) -> Option<&'a Value> {
        self.connection.read(cx).setting(key)
    }

    fn note(&self, key: &KeyPath, problem: Option<String>, cx: &App) -> Option<Note> {
        let not_saved = self.connection.read(cx).why_not_saved(key);
        not_saved
            .map(|reason| Note::Failure(labels::not_saved(reason)))
            .or(problem.map(Note::Problem))
    }

    fn picker(&self, picker: Picker, cx: &Context<SettingsPage>) -> (Div, Option<Note>) {
        let key = picker.key();
        let Shown { now, problem } = picker.shown(self.value(&key, cx), cx);
        let open = cx.listener(move |page, _, window, cx| page.open_picker(picker, window, cx));
        let dropdown = self.dropdown(MenuOf::Picker(picker), picker.id(), now, open, cx);
        (dropdown, self.note(&key, problem, cx))
    }

    fn dropdown(
        &self,
        of: MenuOf,
        id: &'static str,
        now: SharedString,
        open: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
        cx: &Context<SettingsPage>,
    ) -> Div {
        let menu = self.menu.as_ref().filter(|menu| menu.of == of);
        let control = match (self.can_change(cx), menu) {
            (false, _) => dropdown_you_cant_open(id, now, cx),
            (true, Some(_)) => dropdown(id, now, cx),
            (true, None) => dropdown(id, now, cx).on_click(open),
        };
        let menu = menu.map(|menu| under_the_control(menu.view.clone()));
        div()
            .relative()
            .flex_none()
            .child(control.debug_selector(move || id.to_string()))
            .children(menu)
    }

    fn switch(&self, switch: Switch, cx: &Context<SettingsPage>) -> (Div, Option<Note>) {
        let key = switch.key();
        let Shown { now, problem } = switch.shown(self.value(&key, cx));
        let control = toggle(switch.id(), now, cx)
            .disabled(!self.can_change(cx))
            .on_click(cx.listener(move |page, is_on: &bool, _, cx| page.flip(switch, *is_on, cx)));
        let control = div()
            .flex_none()
            .debug_selector(move || switch.id().to_string())
            .child(control);
        (control, self.note(&key, problem, cx))
    }

    fn shortcut_row(&self, row: &'static Row, cx: &Context<SettingsPage>) -> AnyElement {
        if self.recording.is_some() {
            return self.setting_row(row, labels::PRESS_A_KEY, None, self.keys_box(cx), cx);
        }
        let key = shortcut_key();
        let value = self.value(&key, cx);
        let read = Setting::read(value);
        let cant_read = value
            .filter(|_| read.is_err())
            .map(labels::cant_read)
            .or_else(|| shortcut::why_it_doesnt_work(cx).map(|why| labels::refused(&why)));
        let now = shortcut_label(&read.unwrap_or_default());
        let open = cx.listener(|page, _, window, cx| page.open_shortcut_menu(window, cx));
        let dropdown = self.dropdown(MenuOf::Shortcut, "pick-shortcut", now, open, cx);
        let note = self.note(&key, cant_read, cx);
        self.setting_row(row, row.detail, note, dropdown, cx)
    }

    fn keys_box(&self, cx: &Context<SettingsPage>) -> Stateful<Div> {
        let palette = cx.palette();
        div()
            .id("press-the-keys")
            .debug_selector(|| "press-the-keys".to_string())
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(px(130.))
            .h(px(28.))
            .rounded(px(6.))
            .border_1()
            .border_color(hsla(palette.active))
            .bg(hsla(palette.ice))
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(palette.tako_blue_text))
            .on_mouse_down_out(cx.listener(|page, _, _, cx| page.cancel_recording(cx)))
            .child(labels::PRESS_THE_KEYS)
    }

    fn tako_command_row(&self, row_: &'static Row, cx: &Context<SettingsPage>) -> AnyElement {
        let install = |kind, label: &'static str| {
            button("install-tako-command", label, kind, cx)
                .debug_selector(|| "install-tako-command".to_string())
        };
        let control = match self.tako_command {
            TakoCommand::Installed => div()
                .debug_selector(|| "tako-command-installed".to_string())
                .flex_none()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(cx.palette().success))
                .child(labels::INSTALLED)
                .into_any_element(),
            TakoCommand::Installing => {
                install(ButtonKind::Waiting, labels::INSTALLING).into_any_element()
            }
            TakoCommand::NotThere | TakoCommand::Failed(_) => {
                install(ButtonKind::Secondary, labels::INSTALL)
                    .on_click(cx.listener(|page, _, _, cx| page.install_the_tako_command(cx)))
                    .into_any_element()
            }
        };
        let note = match &self.tako_command {
            TakoCommand::Failed(reason) => Some(Note::Failure(labels::not_installed(reason))),
            _ => None,
        };
        let look = RowLook {
            row: row_,
            detail: row_.detail,
            note,
            is_off: false,
        };
        row(look, control, cx)
    }
}

fn under_the_control(menu: impl IntoElement) -> Div {
    let menu = anchored()
        .anchor(Anchor::TopRight)
        .snap_to_window_with_margin(px(WINDOW_MARGIN))
        .child(menu);
    div()
        .absolute()
        .right_0()
        .bottom(px(-MENU_GAP))
        .child(deferred(menu).with_priority(MENU_PRIORITY))
}

fn settings_file_lines(cx: &App) -> Div {
    let palette = cx.palette();
    let open = div()
        .id("open-settings-file")
        .debug_selector(|| "open-settings-file".to_string())
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(palette.tako_blue_text))
        .on_click(|_, _, cx| settings_file::open(cx))
        .child(labels::OPEN_FILE);
    div()
        .flex()
        .flex_col()
        .flex_none()
        .items_start()
        .gap(px(5.))
        .pl(px(10.))
        .child(
            div()
                .text_role(TextRole::MonoSmall, cx)
                .text_color(hsla(palette.muted))
                .child(labels::SETTINGS_FILE),
        )
        .child(text_button(open, cx))
}

impl Render for SettingsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<SettingsPage>) -> impl IntoElement {
        let palette = cx.palette();
        let query = self.query(cx);
        let found = (!query.is_empty()).then(|| rows::matching(&query));
        div()
            .debug_selector(|| "settings-page".to_string())
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .pt(px(28.))
            .px(px(32.))
            .child(
                div()
                    .text_role(TextRole::Title, cx)
                    .text_color(hsla(palette.text))
                    .child(labels::SETTINGS),
            )
            .child(
                div()
                    .mt_2()
                    .text_role(TextRole::Body, cx)
                    .text_color(hsla(palette.muted))
                    .child(labels::SUBTITLE),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .mt_6()
                    .gap_6()
                    .child(self.sections(found.as_deref(), cx).pb(px(30.)))
                    .child(
                        div()
                            .id("settings-rows")
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .overflow_y_scroll()
                            .pb(px(30.))
                            .child(self.content(found.as_deref(), cx)),
                    ),
            )
    }
}
