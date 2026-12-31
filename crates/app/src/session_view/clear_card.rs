use std::path::PathBuf;

use gpui::{
    AnyElement, App, Context, Div, Entity, IntoElement, ParentElement, Styled, Window, div, px,
};
use tako_protocol::types::SessionId;

use super::SessionView;
use crate::clear_card::ClearCard;
use crate::editor::view::OpenInEditor;
use crate::progress_page::ToClear;
use crate::theme::{TakoTheme, hsla};

impl SessionView {
    pub fn clear_card(&self) -> &Entity<ClearCard> {
        &self.clear_card
    }

    pub fn show_the_change(
        &mut self,
        worktree: PathBuf,
        path: String,
        cx: &mut Context<SessionView>,
    ) {
        self.side_pane.update(cx, |pane, cx| {
            pane.show_file_once_listed(worktree, path, cx)
        });
    }

    pub fn open_the_file_to_clear(
        &mut self,
        path: PathBuf,
        window: &Window,
        cx: &mut Context<SessionView>,
    ) {
        self.clear_card
            .update(cx, |card, _| card.waits_for_the_editor());
        self.open_the_file(path, window, cx);
    }

    pub fn open_the_file(&mut self, path: PathBuf, window: &Window, cx: &mut Context<SessionView>) {
        self.open_file_once_loaded(OpenInEditor { path, at: None }, window, cx);
    }

    pub fn ask_what_it_does(
        &mut self,
        session: SessionId,
        what: ToClear,
        window: &mut Window,
        cx: &mut Context<SessionView>,
    ) {
        self.clear_card
            .update(cx, |card, cx| card.ask(session, what, window, cx));
    }

    pub(super) fn asked_to_clear_one(&self, cx: &App) -> Option<AnyElement> {
        let card = &self.clear_card;
        card.read(cx)
            .asks()
            .then(|| card.clone().into_any_element())
    }

    pub(super) fn how_clearing_ended(&self, cx: &App) -> Option<AnyElement> {
        let card = &self.clear_card;
        let is_over = card.read(cx).says_how_it_ended();
        is_over.then(|| card.clone().into_any_element())
    }

    pub(super) fn over_the_clear_card(&self, code: impl IntoElement, cx: &App) -> Div {
        let palette = cx.palette();
        let framed = |card| {
            div()
                .overflow_hidden()
                .rounded(px(13.))
                .border_1()
                .border_color(hsla(palette.ice_strong))
                .child(card)
                .into_any_element()
        };
        let card = self.asked_to_clear_one(cx).map(framed);
        let card = card.or_else(|| self.how_clearing_ended(cx));
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(div().flex().flex_col().flex_1().min_h_0().child(code))
            .children(card.map(|card| div().flex_none().p(px(12.)).child(card)))
    }
}
