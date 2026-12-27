use std::path::Path;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Context, Div, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};
use serde_json::{Value, json};
use tako_protocol::meaning::{Meaning, MeaningState};
use tako_protocol::storage::KeyPath;
use tako_terminal::visible;

use super::KnowledgeLibrary;
use super::folders::Linked;
use super::view::{bar, small, title_and_why};
use crate::connection::settings::SEARCH_BY_MEANING;
use crate::parts::button::{ButtonKind, button};
use crate::parts::error_line::{ASK_AN_AGENT, error_box};
use crate::settings_page::labels::meaning as labels;
use crate::settings_page::parts::{RowLook, card, detail_text, drawing_row, quiet_text};
use crate::settings_page::pictures;
use crate::theme::palette::Color;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const ABOVE_WRAPPED_PICTURES: f32 = 7.;
const ROW_HEIGHT: f32 = 45.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Act {
    TurnOn,
    TurnOff,
    Stop,
    TryAgain,
}

impl Act {
    fn label(self) -> &'static str {
        match self {
            Act::TurnOn => labels::TURN_ON,
            Act::TurnOff => labels::TURN_OFF,
            Act::Stop => labels::STOP,
            Act::TryAgain => labels::TRY_AGAIN,
        }
    }

    fn id(self) -> &'static str {
        match self {
            Act::TurnOn => "turn-on",
            Act::TurnOff => "turn-off",
            Act::Stop => "stop",
            Act::TryAgain => "try-again",
        }
    }
}

impl KnowledgeLibrary {
    fn meaning_of(&self, folder: &Linked) -> Meaning {
        self.status_of(folder)
            .map(|status| status.meaning.clone())
            .unwrap_or_default()
    }

    fn any_is(&self, state: MeaningState) -> bool {
        self.linked
            .iter()
            .any(|folder| self.meaning_of(folder).state == state)
    }

    pub(super) fn searches_by_meaning(&self) -> bool {
        self.linked
            .iter()
            .any(|folder| self.meaning_of(folder).state != MeaningState::Off)
    }

    pub(super) fn meaning_panel(&self, cx: &Context<KnowledgeLibrary>) -> Option<Div> {
        if self.linked.is_empty() {
            return None;
        }
        let look = RowLook {
            id: "search-by-meaning",
            title: labels::SEARCH_BY_MEANING.to_string(),
            detail: Some(
                detail_text(labels::WHAT_IT_DOES, false, cx)
                    .pb(px(ABOVE_WRAPPED_PICTURES))
                    .into_any_element(),
            ),
            note: None,
            is_off: false,
        };
        let picture = drawing_row(look, pictures::meaning::draw(cx), cx);
        let rows = self
            .linked
            .iter()
            .enumerate()
            .map(|(place, folder)| self.meaning_row(place, folder, cx));
        let panel = div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .mt(px(4.))
            .children(self.no_model_box(cx))
            .child(card(std::iter::once(picture).chain(rows), cx))
            .children(self.meaning_note(cx));
        Some(panel)
    }

    fn meaning_note(&self, cx: &App) -> Option<Div> {
        if self.any_is(MeaningState::Paused) {
            let color = hsla(cx.palette().soon);
            Some(quiet_text(labels::LOW_POWER_MODE, cx).text_color(color))
        } else {
            self.any_is(MeaningState::Download)
                .then(|| quiet_text(labels::LATER_FOLDERS_SKIP_THIS, cx))
        }
    }

    fn no_model_box(&self, cx: &Context<KnowledgeLibrary>) -> Option<Div> {
        let (folder, meaning) = self
            .linked
            .iter()
            .map(|folder| (folder, self.meaning_of(folder)))
            .find(|(_, meaning)| meaning.state == MeaningState::NoModel)?;
        let reason = meaning.error.unwrap_or_default();
        let text = title_and_why(labels::NO_MODEL.to_string(), visible(&reason), cx)
            .children(self.ask_error.clone());
        let ask = button(
            "ask-about-the-model",
            ASK_AN_AGENT,
            ButtonKind::Secondary,
            cx,
        )
        .debug_selector(|| "ask-about-the-model".to_string())
        .on_click(cx.listener(move |_, _, _, cx| {
            super::ask(labels::NO_MODEL.to_string(), reason.clone(), cx)
        }));
        let root = folder.path.clone();
        let again = button("get-the-model", labels::TRY_AGAIN, ButtonKind::Primary, cx)
            .debug_selector(|| "get-the-model".to_string())
            .on_click(cx.listener(move |library, _, _, cx| library.read_again(&root, cx)));
        Some(error_box(text, vec![ask, again], cx).debug_selector(|| "no-model".to_string()))
    }

    fn state_text(&self, meaning: &Meaning, cx: &App) -> (Option<String>, Color) {
        let palette = cx.palette();
        let done = share(meaning);
        let text = match meaning.state {
            MeaningState::Off => {
                let seconds = meaning.seconds_left.filter(|_| meaning.total > 0);
                return (seconds.map(labels::about), palette.muted);
            }
            MeaningState::Waiting if !self.any_is(MeaningState::Download) => {
                (labels::WAITS_ITS_TURN.to_string(), palette.muted)
            }
            MeaningState::Waiting | MeaningState::NoModel => {
                (labels::WAITS_FOR_THE_MODEL.to_string(), palette.muted)
            }
            MeaningState::Download => (
                labels::getting_the_model(meaning.done, meaning.total),
                palette.tako_blue_text,
            ),
            MeaningState::Reading => (
                labels::reading_with_time(done, meaning.seconds_left),
                palette.tako_blue_text,
            ),
            MeaningState::Paused => (labels::reading(done), palette.muted),
            MeaningState::Ready => (labels::ON.to_string(), palette.success),
            MeaningState::Stopped => (labels::STOPPED.to_string(), palette.error),
        };
        (Some(text.0), text.1)
    }

    fn meaning_row(
        &self,
        place: usize,
        folder: &Linked,
        cx: &Context<KnowledgeLibrary>,
    ) -> AnyElement {
        let palette = cx.palette();
        let meaning = self.meaning_of(folder);
        let (text, color) = self.state_text(&meaning, cx);
        let act = match meaning.state {
            MeaningState::Off => Act::TurnOn,
            MeaningState::Ready => Act::TurnOff,
            MeaningState::Stopped => Act::TryAgain,
            _ => Act::Stop,
        };
        let has_a_bar = matches!(
            meaning.state,
            MeaningState::Download | MeaningState::Reading | MeaningState::Paused
        );
        let why = meaning
            .error
            .as_deref()
            .filter(|_| meaning.state == MeaningState::Stopped)
            .map(visible);
        let name = folder.name.clone();
        let line = div()
            .flex()
            .items_center()
            .gap(px(13.))
            .h(px(ROW_HEIGHT))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_role(TextRole::Button, cx)
                    .text_color(hsla(palette.text))
                    .child(folder.name.clone()),
            )
            .children(text.map(|text| small(text, color, cx)))
            .children(why.clone().map(|why| self.ask_why(place, folder, why, cx)))
            .child(self.act_button(place, folder, act, cx));
        div()
            .debug_selector(move || format!("meaning-{name}"))
            .px(px(16.))
            .child(line)
            .when(has_a_bar, |row| {
                row.child(bar(share(&meaning), cx).mt(px(-2.)).mb(px(10.)))
            })
            .children(why.map(|why| {
                div()
                    .mt(px(-7.))
                    .pb(px(10.))
                    .text_role(TextRole::Detail, cx)
                    .text_color(hsla(palette.error))
                    .child(why)
            }))
            .into_any_element()
    }

    fn ask_why(
        &self,
        place: usize,
        folder: &Linked,
        why: String,
        cx: &Context<KnowledgeLibrary>,
    ) -> AnyElement {
        let output = format!("{}: {why}", folder.path.display());
        button(
            ("ask-why-it-stopped", place),
            ASK_AN_AGENT,
            ButtonKind::Secondary,
            cx,
        )
        .debug_selector(|| "ask-why-it-stopped".to_string())
        .on_click(cx.listener(move |_, _, _, cx| {
            super::ask(labels::READING_STOPPED.to_string(), output.clone(), cx)
        }))
        .into_any_element()
    }

    fn act_button(
        &self,
        place: usize,
        folder: &Linked,
        act: Act,
        cx: &Context<KnowledgeLibrary>,
    ) -> AnyElement {
        let name = folder.name.clone();
        let can_change = self.can_change(cx);
        let kind = if can_change {
            ButtonKind::Secondary
        } else {
            ButtonKind::Disabled
        };
        let folder = folder.clone();
        button((act.id(), place), act.label(), kind, cx)
            .debug_selector(move || format!("{}-{name}", act.id()))
            .when(can_change, |button| {
                button.on_click(cx.listener(move |library, _, _, cx| match act {
                    Act::TurnOn => library.turn_on(&folder, cx),
                    Act::TurnOff | Act::Stop => library.turn_off(&folder, cx),
                    Act::TryAgain => library.read_again(&folder.path, cx),
                }))
            })
            .into_any_element()
    }

    fn turn_on(&self, folder: &Linked, cx: &mut Context<KnowledgeLibrary>) {
        let mut list = self.folders_by_meaning(cx);
        list.push(json!(folder.written));
        self.save_folders_by_meaning(list, cx);
    }

    pub(super) fn turn_off(&self, folder: &Linked, cx: &mut Context<KnowledgeLibrary>) {
        let before = self.folders_by_meaning(cx);
        let mut list = before.clone();
        list.retain(|written| {
            let written = written.as_str().map(Path::new);
            let is_this = self
                .by_meaning
                .iter()
                .any(|on| on.path == folder.path && Some(on.written.as_path()) == written);
            !is_this && written != Some(&folder.written)
        });
        if list != before {
            self.save_folders_by_meaning(list, cx);
        }
    }

    fn folders_by_meaning(&self, cx: &App) -> Vec<Value> {
        let setting = self.connection.read(cx).setting(&meaning_key());
        setting
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    }

    fn save_folders_by_meaning(&self, list: Vec<Value>, cx: &mut Context<KnowledgeLibrary>) {
        self.connection.update(cx, |connection, cx| {
            connection.change_setting(meaning_key(), Value::Array(list), cx)
        });
    }

    fn read_again(&self, root: &Path, cx: &mut Context<KnowledgeLibrary>) {
        let root = root.to_path_buf();
        self.connection
            .update(cx, |connection, cx| connection.read_again(root, cx))
            .detach();
    }
}

pub(super) fn meaning_key() -> KeyPath {
    vec![SEARCH_BY_MEANING.to_string()]
}

fn share(meaning: &Meaning) -> f32 {
    meaning.done as f32 / meaning.total.max(1) as f32
}
