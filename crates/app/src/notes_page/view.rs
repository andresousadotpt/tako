use gpui::{
    AnyElement, App, Context, Div, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::Icon;
use gpui_component::input::Input;
use gpui_kit_assets::IconName;
use jiff::Timestamp;
use jiff::tz::TimeZone;
use tako_protocol::ask::{ErrorSource, ShownError};

use super::NotesPage;
use crate::labels::in_your_time;
use crate::labels::notes as labels;
use crate::parts::button::{ButtonKind, button, text_button};
use crate::parts::error_line::ASK_AN_AGENT;
use crate::repos_page::labels::TRY_AGAIN;
use crate::session_view::{AskAnAgent, is_narrow};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const PADDING: f32 = 32.;
const LIST_WIDTH: f32 = 360.;
const GAP: f32 = 16.;
const FIELD_HEIGHT: f32 = 34.;

impl Render for NotesPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<NotesPage>) -> impl IntoElement {
        self.count_the_notes(window, cx);
        self.show_the_first_note(window, cx);
        let is_narrow = is_narrow(window);
        let page = div()
            .debug_selector(|| "notes-page".to_string())
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            .pt(px(28.))
            .px(px(PADDING));
        if self.has_nothing() {
            return page
                .child(self.head(false, cx))
                .child(self.no_notes_yet(is_narrow, cx));
        }
        let shows_the_note = is_narrow && self.shows_the_note && self.note.is_some();
        let page = page.children(self.row_menu(cx));
        if shows_the_note {
            return page
                .child(self.back_link(cx))
                .child(columns(16.).children(self.note.clone()).pb(px(PADDING)));
        }
        let note = self.note.clone().filter(|_| !is_narrow);
        let list = self.list_box(cx);
        let list = if is_narrow {
            list.flex_1()
        } else {
            list.flex_none().w(px(LIST_WIDTH))
        };
        page.child(self.head(true, cx))
            .child(columns(23.).child(list).children(note))
            .child(
                div()
                    .flex_none()
                    .py(px(14.))
                    .text_role(TextRole::Detail, cx)
                    .text_color(hsla(cx.palette().muted))
                    .child(labels::HOW_TO_MAKE_ONE),
            )
    }
}

fn columns(top: f32) -> Div {
    div().flex().flex_1().min_h_0().mt(px(top)).gap(px(GAP))
}

impl NotesPage {
    fn has_nothing(&self) -> bool {
        let has_no_note = self.listed.as_ref().is_some_and(|listed| listed.total == 0);
        has_no_note
            && self.deleted.is_empty()
            && self.note.is_none()
            && !self.is_indexing
            && self.cant_list.is_none()
    }

    fn head(&self, has_a_button: bool, cx: &Context<NotesPage>) -> Div {
        let palette = cx.palette();
        let button = has_a_button.then(|| self.new_note_button("new-note", cx));
        div()
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(9.))
            .child(
                div()
                    .text_role(TextRole::Title, cx)
                    .text_color(hsla(palette.text))
                    .child(labels::TITLE),
            )
            .child(
                div()
                    .text_role(TextRole::Body, cx)
                    .text_color(hsla(palette.muted))
                    .child(labels::WHAT_IT_IS),
            )
            .children(button.map(|button| div().absolute().top_0().right_0().child(button)))
    }

    fn back_link(&self, cx: &Context<NotesPage>) -> Div {
        let link = text_button(div().id("all-notes"), labels::ALL_NOTES, cx)
            .debug_selector(|| "all-notes".to_string())
            .flex()
            .items_center()
            .gap(px(4.))
            .text_role(TextRole::Body, cx)
            .text_color(hsla(cx.palette().tako_blue_text))
            .on_click(cx.listener(|page, _, _, cx| page.back_to_all_notes(cx)))
            .child(Icon::new(IconName::ChevronLeft).size(px(12.)))
            .child(labels::ALL_NOTES);
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .child(link)
            .child(self.new_note_button("new-note", cx))
    }

    fn list_box(&self, cx: &Context<NotesPage>) -> Div {
        let palette = cx.palette();
        let box_of_the_list = div()
            .debug_selector(|| "notes-list".to_string())
            .flex()
            .flex_col()
            .min_h_0()
            .min_w_0()
            .rounded(px(10.))
            .border_1()
            .border_color(hsla(palette.border))
            .overflow_hidden()
            .child(self.controls(cx));
        let rows: AnyElement = if let Some(why) = &self.cant_list {
            self.cant_list_box(why, cx).into_any_element()
        } else if self.rows.is_empty() && self.listed.is_some() && !self.is_indexing {
            self.no_results(cx)
        } else {
            self.rows(cx).into_any_element()
        };
        box_of_the_list
            .children(self.indexing_line(cx))
            .children(self.cant_change.clone().map(|text| {
                quiet_line(cx)
                    .debug_selector(|| "cant-change-note".to_string())
                    .text_color(hsla(palette.soon))
                    .child(text)
            }))
            .child(rows)
    }

    fn controls(&self, cx: &Context<NotesPage>) -> Div {
        let palette = cx.palette();
        let icon = Icon::new(IconName::Search)
            .size(px(12.))
            .text_color(hsla(palette.muted));
        let input = Input::new(&self.search)
            .prefix(icon)
            .cleanable(true)
            .text_role(TextRole::Body, cx);
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(8.))
            .p(px(12.))
            .border_b_1()
            .border_color(hsla(palette.border))
            .child(
                div()
                    .debug_selector(|| "search-notes".to_string())
                    .child(Styled::h(input, px(FIELD_HEIGHT))),
            )
            .child(self.filter_chips(cx))
    }

    fn indexing_line(&self, cx: &App) -> Option<Div> {
        let total = self.listed.as_ref().map_or(0, |listed| listed.total);
        self.is_indexing.then(|| {
            quiet_line(cx)
                .debug_selector(|| "indexing-notes".to_string())
                .text_color(hsla(cx.palette().muted))
                .child(labels::indexing(total as usize))
        })
    }

    fn cant_list_box(&self, why: &str, cx: &Context<NotesPage>) -> Div {
        let palette = cx.palette();
        let shown = why.to_string();
        let ask = button("ask-about-notes", ASK_AN_AGENT, ButtonKind::Secondary, cx)
            .debug_selector(|| "ask-about-notes".to_string())
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(ask_about(&shown))));
        let again = button("list-notes-again", TRY_AGAIN, ButtonKind::Primary, cx)
            .debug_selector(|| "list-notes-again".to_string())
            .on_click(cx.listener(|page, _, _, cx| {
                page.cant_list = None;
                page.read_again(cx);
                cx.notify();
            }));
        let about = self.ask_error.as_ref();
        let ask_error = about
            .filter(|(source, _)| *source == ErrorSource::Index)
            .map(|(_, reason)| div().text_color(hsla(palette.error)).child(reason.clone()));
        div()
            .debug_selector(|| "cant-list-notes".to_string())
            .flex()
            .flex_col()
            .gap(px(12.))
            .p(px(16.))
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(palette.muted))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_role(TextRole::Label, cx)
                            .text_color(hsla(palette.error))
                            .child(labels::CANT_LIST),
                    )
                    .child(why.to_string())
                    .children(ask_error),
            )
            .child(div().flex().gap_2().child(ask).child(again))
    }
}

fn quiet_line(cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex_none()
        .px(px(12.))
        .py(px(9.))
        .border_b_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.subtle))
        .text_role(TextRole::Detail, cx)
}

fn ask_about(why: &str) -> AskAnAgent {
    AskAnAgent {
        source: ErrorSource::Index,
        shown: ShownError {
            message: labels::CANT_LIST.to_string(),
            output: why.to_string(),
            at: in_your_time(&Timestamp::now().to_string(), &TimeZone::system()),
        },
        folder: None,
    }
}
