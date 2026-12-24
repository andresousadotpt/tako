use std::time::Duration;

use gpui::Context;
use tako_protocol::CallError;
use tako_protocol::language_server::LanguageServerFoundSymbols;

use super::PaletteView;
use super::one_group::{GroupsShown, OnlyGroup};
use crate::connection::ServerKey;
use crate::labels::symbol_search::cant_start;
use crate::palette::files::Answer;
use crate::palette::rows::Pick;
use crate::palette::symbol_search::{CallNumber, ShownSymbols, SymbolQuery, Wanted};

pub const PAUSE_IN_TYPING: Duration = Duration::from_millis(150);

impl PaletteView {
    pub(super) fn look_for_symbols(&mut self, cx: &mut Context<PaletteView>) {
        let text = self.field.read(cx).value().trim().to_string();
        let is_only_symbols = self.groups_shown == GroupsShown::Symbols;
        let has_nothing_to_find = text.is_empty() && !is_only_symbols;
        let connection = self.connection.read(cx);
        let Some(session) = connection.session_to_search(self.session.as_ref()) else {
            return self.show_no_symbols(ShownSymbols::NoSession);
        };
        if !self.linked(cx) {
            self.show_no_symbols(ShownSymbols::WaitForTakod);
        } else if has_nothing_to_find || !self.groups_shown.has(OnlyGroup::Symbols) {
            self.show_no_symbols(ShownSymbols::Nothing);
        } else {
            let query = SymbolQuery {
                session: session.session.clone(),
                text,
                server_changes: connection.language_server_changes(),
            };
            self.want_symbols(query, cx);
        }
    }

    fn show_no_symbols(&mut self, instead: ShownSymbols) {
        self.asks_after_the_pause = None;
        self.symbols.show_instead(instead);
    }

    fn want_symbols(&mut self, query: SymbolQuery, cx: &mut Context<PaletteView>) {
        let names_nothing_yet = query.text.is_empty();
        if self.symbols.want(query) == Wanted::Same {
            return;
        }
        if names_nothing_yet {
            self.asks_after_the_pause = None;
            self.ask_for_symbols(cx);
            return;
        }
        self.asks_after_the_pause = Some(cx.spawn(async move |palette, cx| {
            cx.background_executor().timer(PAUSE_IN_TYPING).await;
            palette
                .update(cx, |palette, cx| palette.ask_for_symbols(cx))
                .ok();
        }));
    }

    fn ask_for_symbols(&mut self, cx: &mut Context<PaletteView>) {
        let Some((call, params)) = self.symbols.next_call() else {
            return;
        };
        let asking = self
            .connection
            .update(cx, |connection, cx| connection.find_symbols(params, cx));
        cx.spawn(async move |palette, cx| {
            let answer = asking.await;
            palette
                .update(cx, |palette, cx| palette.symbols_answered(call, answer, cx))
                .ok();
        })
        .detach();
    }

    fn symbols_answered(
        &mut self,
        call: CallNumber,
        answer: Result<LanguageServerFoundSymbols, CallError>,
        cx: &mut Context<PaletteView>,
    ) {
        if self.symbols.answer(call, answer) == Answer::Old {
            return;
        }
        if self.groups_shown != GroupsShown::Symbols || self.you_picked_the_row {
            self.list_rows_again(cx);
            return;
        }
        self.show_the_first_of_the_new_rows(cx);
        if std::mem::take(&mut self.enter_waits_for_the_answer) {
            self.open_the_first_symbol(cx);
        }
    }

    fn open_the_first_symbol(&mut self, cx: &mut Context<PaletteView>) {
        if let Some(Pick::Symbol(symbol)) = self.selected_row().map(|row| &row.pick) {
            let file = symbol.file.clone();
            self.open_file(file, cx);
        }
    }

    pub(super) fn try_failed_symbols_again(&mut self, cx: &mut Context<PaletteView>) {
        if self.symbols.has_failed() {
            self.try_the_symbols_again(cx);
        }
    }

    pub(super) fn try_the_symbols_again(&mut self, cx: &mut Context<PaletteView>) {
        self.symbols.forget_the_query();
        self.look_for_symbols(cx);
        self.list_rows_again(cx);
    }

    pub(super) fn start_the_server_again(
        &mut self,
        server: ServerKey,
        cx: &mut Context<PaletteView>,
    ) {
        let language = server.language;
        let starting = self.connection.update(cx, |connection, cx| {
            connection.start_language_server(server, cx)
        });
        cx.spawn(async move |palette, cx| {
            let started = starting.await;
            palette
                .update(cx, |palette, cx| {
                    palette.error = started
                        .err()
                        .map(|error| cant_start(language, &error.to_string()));
                    palette.try_the_symbols_again(cx);
                })
                .ok();
        })
        .detach();
    }
}
