use gpui::prelude::FluentBuilder;
use gpui::{
    Anchor, AnyElement, App, Context, Div, InteractiveElement, IntoElement, ParentElement, Render,
    Stateful, StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::input::Input;
use gpui_component::{ActiveTheme, Icon, Sizable};
use gpui_kit_assets::IconName;
use serde_json::Value;
use tako_protocol::storage::KeyPath;

use crate::agent_catalog::OpenTheCatalog;
use crate::labels::agent_catalog::ADD_AGENT;
use crate::parts::button::{ButtonKind, button, text_button};
use crate::parts::dropdown::{dropdown, dropdown_you_cant_open};
use crate::parts::error_line::{ASK_AN_AGENT, error_box};
use crate::parts::key_cap::key_to_press;
use crate::parts::menu::{opens_a_menu, under_the_control};
use crate::parts::picture_cards::{PictureCard, PictureCards};
use crate::settings_page::parts::{
    Note, RowLook, block_heading, card, detail_text, picture_row, quiet_text, row, section_row,
};
use crate::settings_page::rows::{self, AboutYourMac, Block, Control, Row};
use crate::settings_page::sections::Section;
use crate::settings_page::values::{FontPicker, Picker, Shown};
use crate::settings_page::{MenuOf, SettingsPage, TakoCommand, labels, reset, shortcut_key};
use crate::shortcut;
use crate::shortcut::keys::Setting;
use crate::tako_home;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const SECTIONS_WIDTH: f32 = 200.;
const WIDEST_CARD: f32 = 892.;
const COMMAND_WIDTH: f32 = 114.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Names {
    Short,
    Full,
}

impl SettingsPage {
    fn sections(&self, found: Option<&[&'static Row]>, cx: &Context<SettingsPage>) -> Div {
        let is_listed = |section: &Section| match found {
            Some(rows) => {
                rows.iter().any(|row| row.section == *section) || self.is_named(*section, cx)
            }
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

    fn is_named(&self, section: Section, cx: &Context<SettingsPage>) -> bool {
        let name = section.label().to_lowercase();
        name.contains(&self.query(cx).to_lowercase())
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
            Some([]) if Section::built().any(|section| self.is_named(section, cx)) => content,
            Some([]) => content.child(
                quiet_text(labels::no_setting_matches(&self.query(cx)), cx)
                    .debug_selector(|| "no-setting-matches".to_string())
                    .pt(px(8.)),
            ),
            Some(rows) => content.children(self.blocks(rows::by_section(rows), Names::Full, cx)),
            None if self.section == Section::KnowledgeLibrary => {
                content.child(self.library.clone())
            }
            None if self.section == Section::AgentsAndModels => content
                .child(self.section_title(cx).child(add_agent_button(cx)))
                .child(self.agents.clone())
                .child(self.tokens.clone()),
            None => content.child(self.section_title(cx)).children(self.blocks(
                rows::of(self.section),
                Names::Short,
                cx,
            )),
        }
    }

    fn section_title(&self, cx: &App) -> Div {
        let title = div()
            .text_role(TextRole::SectionTitle, cx)
            .text_color(hsla(cx.palette().text))
            .child(self.section.label());
        div().flex().items_center().justify_between().child(title)
    }

    fn blocks(&self, blocks: Vec<Block>, names: Names, cx: &Context<SettingsPage>) -> Vec<Div> {
        blocks
            .into_iter()
            .map(|block| {
                let rows: Vec<AnyElement> = block
                    .rows
                    .iter()
                    .map(|row| self.row(row, names, cx))
                    .collect();
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(block_heading(block.heading, block.note, cx))
                    .child(
                        self.failure_in_place_of(&block.rows, cx)
                            .unwrap_or_else(|| card(rows, cx).into_any_element()),
                    )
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
        .on_click(|_, _, cx| tako_home::open_settings_file(cx));
        let banner = error_box(text, vec![ask, open], cx);
        Some(banner.debug_selector(|| "settings-file-broken".to_string()))
    }

    fn failure_in_place_of(&self, rows: &[&Row], cx: &App) -> Option<AnyElement> {
        let is_the_reset = |row: &Row| row.control == Control::YourMac(AboutYourMac::LearnerModel);
        match rows {
            [only] if is_the_reset(only) => reset::row::failure(&self.reset, cx),
            _ => None,
        }
    }

    fn row(&self, row: &'static Row, names: Names, cx: &Context<SettingsPage>) -> AnyElement {
        let look = RowLook {
            id: row.id,
            title: match names {
                Names::Short => row.name.to_string(),
                Names::Full => row.full_name(),
            },
            detail: (!row.detail.is_empty()).then(|| self.detail(row.detail, cx)),
            note: None,
            is_off: !self.can_change(cx),
        };
        match row.control {
            Control::Pictures(picker) => self.picture_row(look, picker, cx),
            Control::Font(picker) => self.font_row(look, picker, cx),
            Control::Shortcut => self.shortcut_row(look, cx),
            Control::TakoCommand => self.tako_command_row(look, cx),
            Control::YourMac(about) => self.your_mac_row(row, about, look, cx),
        }
    }

    fn your_mac_row(
        &self,
        row: &'static Row,
        about: AboutYourMac,
        look: RowLook,
        cx: &Context<SettingsPage>,
    ) -> AnyElement {
        let look = RowLook {
            detail: Some(detail_text(row.detail, false, cx).into_any_element()),
            is_off: false,
            ..look
        };
        match about {
            AboutYourMac::TakoHome => self.tako_home_row(look, cx),
            AboutYourMac::Indexes => self.indexes_row(look, cx),
            AboutYourMac::DiskEncryption => self.disk_encryption_row(look, cx),
            AboutYourMac::YourAgents => self.your_agents_row(look, cx),
            AboutYourMac::RemoveSecrets => self.remove_secrets_row(look, cx),
            AboutYourMac::LearnerModel => self.learner_model_row(look, cx),
        }
    }

    fn detail(&self, text: &'static str, cx: &Context<SettingsPage>) -> AnyElement {
        detail_text(text, !self.can_change(cx), cx).into_any_element()
    }

    fn picture_row(&self, look: RowLook, picker: Picker, cx: &Context<SettingsPage>) -> AnyElement {
        let key = picker.key();
        let Shown { now, problem } = picker.shown(self.value(&key, cx), cx);
        let cards = picker.choices(cx).into_iter().map(|choice| PictureCard {
            is_picked: now.as_ref() == Some(&choice.label),
            picture: choice.picture.draw(cx),
            label: choice.label,
        });
        let cards = PictureCards::new(picker.id(), look.title.clone(), cards.collect());
        let cards = if self.can_change(cx) {
            let page = cx.weak_entity();
            cards.on_pick(move |place, _, cx| {
                page.update(cx, |page, cx| page.pick(picker, place, cx))
                    .ok();
            })
        } else {
            cards
        };
        let is_in_use = match picker {
            Picker::LightSyntaxTheme => !cx.theme().is_dark(),
            Picker::DarkSyntaxTheme => cx.theme().is_dark(),
            _ => false,
        };
        let look = RowLook {
            detail: if is_in_use {
                Some(self.detail(labels::IN_USE_NOW, cx))
            } else {
                look.detail
            },
            note: self.note(&key, problem, cx),
            ..look
        };
        picture_row(look, cards, cx)
    }

    fn font_row(
        &self,
        look: RowLook,
        picker: FontPicker,
        cx: &Context<SettingsPage>,
    ) -> AnyElement {
        let key = picker.key();
        let Shown { now, problem } = picker.shown(self.value(&key, cx), cx);
        let palette = cx.palette();
        let color = if look.is_off {
            palette.faint
        } else {
            palette.text_soft
        };
        let sample = div()
            .mt(px(1.))
            .truncate()
            .text_role(TextRole::Body, cx)
            .text_color(hsla(color))
            .font_family(picker.in_use(cx))
            .child(picker.sample());
        let open = cx.listener(move |page, _, window, cx| page.open_font_menu(picker, window, cx));
        let name = div().font_family(picker.in_use(cx)).child(now);
        let dropdown = self.dropdown(MenuOf::Font(picker), picker.id(), name, open, cx);
        let look = RowLook {
            detail: Some(sample.into_any_element()),
            note: self.note(&key, problem, cx),
            ..look
        };
        row(look, dropdown, cx)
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

    fn dropdown(
        &self,
        of: MenuOf,
        id: &'static str,
        now: impl IntoElement,
        open: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
        cx: &Context<SettingsPage>,
    ) -> Div {
        let menu = self.menu.as_ref().filter(|menu| menu.of == of);
        let control = if self.can_change(cx) {
            let close = cx.listener(|page, _, window, cx| page.close_menu(window, cx));
            opens_a_menu(dropdown(id, now, cx), menu.is_some(), open, close)
        } else {
            dropdown_you_cant_open(id, now, cx)
        };
        let menu = menu.map(|menu| under_the_control(menu.view.clone(), Anchor::TopRight));
        div()
            .relative()
            .flex_none()
            .child(control.debug_selector(move || id.to_string()))
            .children(menu)
    }

    fn shortcut_row(&self, look: RowLook, cx: &Context<SettingsPage>) -> AnyElement {
        if self.recording.is_some() {
            let look = RowLook {
                detail: Some(self.detail(labels::PRESS_A_KEY, cx)),
                ..look
            };
            return row(look, self.keys_box(cx), cx);
        }
        let key = shortcut_key();
        let value = self.value(&key, cx);
        let read = Setting::read(value);
        let cant_read = value
            .filter(|_| read.is_err())
            .map(labels::cant_read)
            .or_else(|| shortcut::why_it_doesnt_work(cx).map(|why| labels::refused(&why)));
        let now = match read.unwrap_or_default() {
            Setting::Off => div().child(labels::OFF),
            Setting::Keys(keys) => {
                let faint = hsla(cx.palette().faint);
                let caps = keys.caps().map(|key| {
                    key_to_press(key, cx).when(look.is_off, |cap| cap.text_color(faint))
                });
                div().flex().gap_1().ml(px(-4.)).children(caps)
            }
        };
        let open = cx.listener(|page, _, window, cx| page.open_shortcut_menu(window, cx));
        let dropdown = self.dropdown(MenuOf::Shortcut, "pick-shortcut", now, open, cx);
        let look = RowLook {
            note: self.note(&key, cant_read, cx),
            ..look
        };
        row(look, dropdown, cx)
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

    fn tako_command_row(&self, look: RowLook, cx: &Context<SettingsPage>) -> AnyElement {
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
            detail: Some(commands(cx).into_any_element()),
            note,
            is_off: false,
            ..look
        };
        row(look, control, cx)
    }
}

fn commands(cx: &App) -> Div {
    let palette = cx.palette();
    let lines = labels::COMMANDS.map(|(command, what_it_starts)| {
        div()
            .flex()
            .items_center()
            .h(px(20.))
            .child(
                div()
                    .w(px(COMMAND_WIDTH))
                    .text_role(TextRole::Mono, cx)
                    .text_color(hsla(palette.text))
                    .child(command),
            )
            .child(detail_text(what_it_starts, false, cx))
    });
    div().mt(px(2.)).children(lines)
}

fn add_agent_button(cx: &Context<SettingsPage>) -> Stateful<Div> {
    button("add-agent", ADD_AGENT, ButtonKind::Secondary, cx)
        .debug_selector(|| "add-agent".to_string())
        .on_click(cx.listener(|_, _, _, cx| cx.emit(OpenTheCatalog)))
}

fn settings_file_lines(cx: &App) -> Div {
    let palette = cx.palette();
    let open = div()
        .id("open-settings-file")
        .debug_selector(|| "open-settings-file".to_string())
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(palette.tako_blue_text))
        .on_click(|_, _, cx| tako_home::open_settings_file(cx))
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
        .child(text_button(open, labels::OPEN_FILE, cx))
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
