use gpui::{
    AnyElement, App, Context, Div, InteractiveElement, IntoElement, ParentElement, Stateful,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use tako_protocol::note::WrittenBy;

use super::NotesPage;
use super::note::reading::note_text;
use crate::labels::notes as labels;
use crate::parts::button::{ButtonKind, button};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const EXAMPLE_WIDTH: f32 = 400.;
const EXAMPLE_TEXT_HEIGHT: f32 = 194.;
const TEXT_WIDTH: f32 = 300.;

impl NotesPage {
    pub(super) fn no_notes_yet(&self, is_narrow: bool, cx: &Context<NotesPage>) -> Div {
        let palette = cx.palette();
        let left = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .justify_center()
            .child(
                div()
                    .text_role(TextRole::SectionTitle, cx)
                    .text_color(hsla(palette.text))
                    .child(labels::NO_NOTES_YET),
            )
            .child(
                div()
                    .mt(px(9.))
                    .max_w(px(TEXT_WIDTH))
                    .text_role(TextRole::Message, cx)
                    .text_color(hsla(palette.muted))
                    .child(labels::WHY_WRITE),
            )
            .child(
                div()
                    .mt(px(18.))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(self.new_note_button("make-the-first-note", cx))
                    .child(
                        div()
                            .text_role(TextRole::Detail, cx)
                            .text_color(hsla(palette.muted))
                            .child(labels::OR_PRESS_ITS_KEYS),
                    ),
            );
        let example = (!is_narrow).then(|| example(cx));
        div()
            .debug_selector(|| "no-notes-yet".to_string())
            .flex()
            .flex_col()
            .mt(px(23.))
            .child(
                div()
                    .flex()
                    .gap(px(28.))
                    .px(px(28.))
                    .py(px(24.))
                    .min_h(px(180.))
                    .rounded(px(10.))
                    .border_1()
                    .border_dashed()
                    .border_color(hsla(palette.border))
                    .bg(hsla(palette.subtle))
                    .child(left)
                    .children(example),
            )
            .child(
                div()
                    .mt(px(16.))
                    .text_role(TextRole::Detail, cx)
                    .text_color(hsla(palette.muted))
                    .child(labels::WHERE_NOTES_COME_FROM),
            )
    }

    pub(super) fn new_note_button(
        &self,
        id: &'static str,
        cx: &Context<NotesPage>,
    ) -> Stateful<Div> {
        button(id, labels::NEW_NOTE_BUTTON, ButtonKind::Primary, cx)
            .debug_selector(move || id.to_string())
            .on_click(cx.listener(|page, _, window, cx| page.new_note(None, window, cx)))
    }

    pub(super) fn no_results(&self, cx: &Context<NotesPage>) -> AnyElement {
        let query = self.query(cx);
        let without_filters = self
            .listed
            .as_ref()
            .map_or(0, |listed| listed.matches_without_filters);
        if self.filters.is_none() {
            let clear = self
                .way_out("clear-the-search", labels::CLEAR_SEARCH, cx)
                .on_click(cx.listener(|page, _, window, cx| page.clear_the_search(window, cx)));
            let title = labels::no_note_matches(&query);
            return nothing(title, labels::CHECK_THE_SPELLING.to_string(), clear, cx);
        }
        if !query.is_empty() {
            let place = self.filters.place(cx);
            let title = labels::no_note_with_the_filters(self.filters.by, place.as_deref(), &query);
            let text = labels::match_without_the_filters(without_filters);
            if without_filters == 0 {
                let clear = self
                    .way_out("clear-the-search", labels::CLEAR_SEARCH, cx)
                    .on_click(cx.listener(|page, _, window, cx| page.clear_the_search(window, cx)));
                return nothing(title, text, clear, cx);
            }
            return nothing(
                title,
                text,
                self.clears_the_filters(labels::CLEAR_FILTERS, cx),
                cx,
            );
        }
        let show_all = self.clears_the_filters(labels::SHOW_ALL_NOTES, cx);
        let (title, text) = match self.filters.only_who() {
            Some(by) => {
                let text = match by {
                    WrittenBy::Bot => labels::BOTS_CAN_SAVE.to_string(),
                    WrittenBy::You | WrittenBy::Tako => String::new(),
                };
                (labels::no_notes_from(by), text)
            }
            None => (labels::NO_NOTE_FITS, String::new()),
        };
        nothing(title.to_string(), text, show_all, cx)
    }

    fn way_out(
        &self,
        id: &'static str,
        label: &'static str,
        cx: &Context<NotesPage>,
    ) -> Stateful<Div> {
        button(id, label, ButtonKind::Secondary, cx).debug_selector(move || id.to_string())
    }

    fn clears_the_filters(&self, label: &'static str, cx: &Context<NotesPage>) -> Stateful<Div> {
        self.way_out("clear-the-filters", label, cx)
            .on_click(cx.listener(|page, _, _, cx| page.clear_the_filters(cx)))
    }

    fn clear_the_search(&mut self, window: &mut Window, cx: &mut Context<NotesPage>) {
        self.search.update(cx, |search, cx| {
            search.set_value("", window, cx);
            search.focus(window, cx);
        });
        self.look_again(cx);
    }
}

fn nothing(title: String, text: String, way_out: Stateful<Div>, cx: &App) -> AnyElement {
    let palette = cx.palette();
    div()
        .debug_selector(|| "no-note-matches".to_string())
        .flex()
        .flex_col()
        .flex_1()
        .items_center()
        .justify_center()
        .p(px(22.))
        .text_center()
        .child(
            div()
                .max_w_full()
                .text_role(TextRole::Heading, cx)
                .text_color(hsla(palette.text))
                .child(title),
        )
        .child(
            div()
                .mt(px(7.))
                .text_role(TextRole::Body, cx)
                .text_color(hsla(palette.muted))
                .child(text),
        )
        .child(way_out.mt(px(14.)))
        .into_any_element()
}

fn example(cx: &App) -> Div {
    let palette = cx.palette();
    let card = div()
        .flex()
        .flex_col()
        .rounded(px(8.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.background))
        .child(
            div()
                .h(px(EXAMPLE_TEXT_HEIGHT))
                .px(px(23.))
                .pt(px(18.))
                .child(note_text("example-note", labels::EXAMPLE, cx)),
        )
        .child(
            div()
                .px(px(23.))
                .py(px(9.))
                .border_t_1()
                .border_color(hsla(palette.border))
                .text_role(TextRole::Small, cx)
                .text_color(hsla(palette.muted))
                .child(labels::EXAMPLE_BOTTOM_LINE),
        );
    div()
        .flex()
        .flex_col()
        .flex_none()
        .w(px(EXAMPLE_WIDTH))
        .mr(px(48.))
        .child(card)
        .child(
            div()
                .mt(px(14.))
                .text_role(TextRole::Small, cx)
                .text_color(hsla(palette.muted))
                .child(labels::AN_EXAMPLE),
        )
}
