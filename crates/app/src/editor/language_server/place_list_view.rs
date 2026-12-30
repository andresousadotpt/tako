use std::iter;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, SharedString, StatefulInteractiveElement,
    Styled, div, px, size,
};
use gpui_component::{ActiveTheme, v_virtual_list};
use tako_protocol::language_server::{LanguageServer, ServerState};

use super::asked::AskedAt;
use super::labels;
use super::place_list::{Content, Found, PlaceList};
use super::place_rows::Row;
use crate::editor::view::EditorView;
use crate::parts::button::{ButtonKind, NamedButton, button};
use crate::parts::error_line::ASK_AN_AGENT;
use crate::parts::place_list::{self as part, Head, Message, PlaceLine};

impl EditorView {
    pub(in crate::editor) fn render_list(&self, cx: &Context<EditorView>) -> Option<AnyElement> {
        let list = self.shown_list()?;
        let close = part::close_button("close-places", cx)
            .on_click(cx.listener(|view, _, window, cx| view.close_list(window, cx)));
        let head = part::head(
            Head {
                title: labels::places_of(list.kind),
                name: Some(list.asked.at.name.clone()),
                switch: None,
                count: list.count().map(SharedString::from),
            },
            close,
            cx,
        );
        let body = match &list.content {
            Content::Found(found) => rows(found, cx),
            Content::None => part::message(
                Message {
                    title: labels::found_none(list.kind).into(),
                    detail: labels::nothing_uses(&list.asked.at.name, self.shown_repo_or_folder())
                        .into(),
                    buttons: Vec::new(),
                    error: None,
                },
                cx,
            )
            .into_any_element(),
            Content::Waiting => self.waiting(
                &list.asked.at,
                labels::finding(list.kind),
                labels::show_when_done(list.kind),
                cx,
            ),
            Content::Failed { has_stopped } => self.failed(list, *has_stopped, cx),
        };
        let shown = part::place_list(head, body, cx)
            .id("place-list")
            .debug_selector(|| "place-list".to_string())
            .track_focus(&list.focus)
            .on_key_down(cx.listener(|view, event, window, cx| {
                view.key_pressed_in_the_list(event, window, cx);
            }));
        Some(shown.into_any_element())
    }

    pub(super) fn waiting(
        &self,
        asked: &AskedAt,
        finding: String,
        show_when_done: String,
        cx: &Context<EditorView>,
    ) -> AnyElement {
        let reads_the_repo = self
            .server_of(&asked.file.path, cx)
            .filter(|server| server.state == ServerState::Starting);
        match reads_the_repo {
            Some(server) => part::message(
                Message {
                    title: labels::why_it_isnt_ready(server, self.shown_repo_or_folder()).into(),
                    detail: show_when_done.into(),
                    buttons: Vec::new(),
                    error: None,
                },
                cx,
            )
            .into_any_element(),
            None => part::waiting(finding, cx).into_any_element(),
        }
    }

    fn failed(&self, list: &PlaceList, has_stopped: bool, cx: &Context<EditorView>) -> AnyElement {
        let path = &list.asked.at.file.path;
        let why = |server: &LanguageServer| labels::why_no_answer(server.language, has_stopped);
        let secondary = ButtonKind::Secondary;
        let try_again = button("find-places-again", labels::TRY_AGAIN, secondary, cx)
            .debug_selector(|| "find-places-again".to_string())
            .on_click(cx.listener(|view, _, window, cx| view.ask_again(window, cx)));
        let ask = button("ask-about-places", ASK_AN_AGENT, secondary, cx)
            .debug_selector(|| "ask-about-places".to_string())
            .on_click(cx.listener(|view, _, _, cx| view.ask_an_agent_about_the_list(cx)));
        part::message(
            Message {
                title: labels::cant_find(list.kind).into(),
                detail: self.server_of(path, cx).map(why).unwrap_or_default().into(),
                buttons: vec![try_again, ask],
                error: self.ask_error_about(path),
            },
            cx,
        )
        .into_any_element()
    }

    fn list_row(&mut self, row: usize, cx: &Context<EditorView>) -> AnyElement {
        let theme = cx.theme().highlight_theme.clone();
        let Some(found) = self.found_list_mut() else {
            return div().into_any_element();
        };
        let index = match found.rows.rows.get(row) {
            Some(Row::File(file)) => {
                let path = file.path.clone();
                return part::file_row(file.badge.as_deref(), path, file.places, row == 0, cx)
                    .into_any_element();
            }
            Some(Row::Place(index)) => *index,
            None => return div().into_any_element(),
        };
        let place = &found.rows.places()[index];
        let line = PlaceLine {
            number: labels::line_number(place.at.line),
            text: place.text.replace('\t', " ").into(),
            lit: iter::once(place.name.start as usize..place.name.end as usize).collect(),
            colors: found.colors.of(index, &place.path, &place.text, &theme),
            is_picked: found.picked == index,
        };
        part::place_row(line, cx)
            .id(("place-row", index))
            .button_named(place.text.trim().to_string())
            .debug_selector(move || format!("place-row-{index}"))
            .on_click(cx.listener(move |view, _, window, cx| {
                view.open_from_the_list(index, window, cx);
            }))
            .into_any_element()
    }
}

fn rows(found: &Found, cx: &Context<EditorView>) -> AnyElement {
    let rows = found.rows.rows.iter().enumerate();
    let sizes = rows
        .map(|(index, row)| {
            let height = match row {
                Row::File(_) => part::file_row_height(index == 0),
                Row::Place(_) => part::PLACE_ROW,
            };
            size(px(0.), px(height))
        })
        .collect();
    let list = v_virtual_list(
        cx.entity(),
        "place-rows",
        Rc::new(sizes),
        |view, rows: Range<usize>, _, cx| rows.map(|row| view.list_row(row, cx)).collect(),
    )
    .track_scroll(&found.scroll)
    .size_full();
    part::scrolling_rows(list, &found.scroll, cx).into_any_element()
}
