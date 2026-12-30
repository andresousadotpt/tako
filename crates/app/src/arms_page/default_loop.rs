use std::path::Path;

use gpui::{
    Anchor, AppContext, Context, Div, InteractiveElement, ParentElement, SharedString, Styled,
    Window, div, px,
};
use serde_json::{Value, json};
use tako_protocol::loop_file::{LoopFile, LoopFileContent};
use tako_terminal::visible;

use super::nearest::{Definition, nearest};
use super::{ArmsPage, MENU_WIDTH, MenuOf, Pick, labels};
use crate::labels::task::capitalized;
use crate::parts::dropdown::{dropdown, dropdown_you_cant_open};
use crate::settings_page::menu::{ChoiceMenu, MenuKind};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const SETTING: &str = "default_loop";
pub const AUTO: &str = "auto";

pub struct LoopToPick {
    pub name: String,
    pub label: String,
}

pub fn loops_to_pick(files: &[LoopFile], folder: Option<&Path>) -> Vec<LoopToPick> {
    let auto = LoopToPick {
        name: AUTO.to_string(),
        label: labels::AUTO.to_string(),
    };
    let loops = nearest(files, folder).into_iter();
    let loops = loops.filter_map(|file| match &file.content {
        LoopFileContent::Loop(fields) => Some(LoopToPick {
            name: file.name().to_string(),
            label: match &fields.shown_name {
                Some(shown) => visible(shown),
                None => capitalized(&visible(&file.name)),
            },
        }),
        LoopFileContent::Error(_) => None,
    });
    std::iter::once(auto).chain(loops).collect()
}

pub fn label_of(name: &str, choices: &[LoopToPick]) -> String {
    let choice = choices.iter().find(|choice| choice.name == name);
    choice.map_or_else(
        || capitalized(&visible(name)),
        |choice| choice.label.clone(),
    )
}

impl ArmsPage {
    pub(super) fn default_loop(&self, cx: &Context<ArmsPage>) -> Div {
        let picked = self.picked_default(cx);
        let label = label_of(&picked, &self.loops_for_every_repo());
        let connection = self.connection.read(cx);
        let can_save = connection.settings_arrived() && connection.settings_file_error().is_none();
        let control = if can_save {
            let open = cx.listener(|page, _, window, cx| page.open_default_menu(window, cx));
            let control = dropdown("default-loop", label, cx);
            self.opens(&MenuOf::DefaultLoop, control, open, cx)
        } else {
            dropdown_you_cant_open("default-loop", label, cx)
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.))
            .child(
                div()
                    .text_role(TextRole::Detail, cx)
                    .text_color(hsla(cx.palette().muted))
                    .child(labels::YOUR_DEFAULT_LOOP),
            )
            .child(
                div()
                    .relative()
                    .child(control.debug_selector(|| "default-loop".to_string()))
                    .children(self.menu_under(&MenuOf::DefaultLoop, Anchor::TopRight)),
            )
    }

    pub(super) fn default_loop_not_saved(&self, cx: &Context<ArmsPage>) -> Option<Div> {
        let why = self.connection.read(cx).why_not_saved(&key())?;
        Some(
            div()
                .debug_selector(|| "default-loop-not-saved".to_string())
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(cx.palette().error))
                .child(labels::cant_save_your_default(why)),
        )
    }

    pub fn open_default_menu(&mut self, window: &mut Window, cx: &mut Context<ArmsPage>) {
        let picked = self.picked_default(cx);
        let choices = self.loops_for_every_repo();
        let place = choices.iter().position(|choice| choice.name == picked);
        let (names, picks): (Vec<SharedString>, Vec<Pick>) = choices
            .into_iter()
            .map(|choice| (choice.label.into(), Pick::DefaultLoop(choice.name)))
            .unzip();
        let menu = cx.new(|cx| {
            ChoiceMenu::new(names, place, MenuKind::Plain, window, cx).with_width(MENU_WIDTH)
        });
        self.open_menu(MenuOf::DefaultLoop, menu, picks, window, cx);
    }

    pub(super) fn set_the_default_loop(&mut self, name: String, cx: &mut Context<ArmsPage>) {
        if name == self.picked_default(cx) {
            return;
        }
        self.connection.update(cx, |connection, cx| {
            connection.change_setting(key(), json!(name), cx)
        });
    }

    fn picked_default(&self, cx: &Context<ArmsPage>) -> String {
        let setting = self.connection.read(cx).setting(&key());
        let name = setting.and_then(Value::as_str).unwrap_or(AUTO);
        name.to_string()
    }

    fn loops_for_every_repo(&self) -> Vec<LoopToPick> {
        loops_to_pick(&self.loops.files, None)
    }
}

fn key() -> Vec<String> {
    vec![SETTING.to_string()]
}
