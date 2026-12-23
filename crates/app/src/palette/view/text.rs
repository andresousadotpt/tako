use gpui::{
    App, AppContext, Context, Div, InteractiveElement, IntoElement, ParentElement, Pixels, Role,
    Stateful, StatefulInteractiveElement, Styled, Toggled, Window, div, px,
};
use tako_protocol::CallError;
use tako_protocol::file::{MAX_FOUND_LINES, TextFound};
use tako_protocol::types::SessionSummary;
use tako_search::text::TextQuery;

use super::PaletteView;
use crate::editor::line_colors::highlighters;
use crate::labels;
use crate::labels::text_search as text;
use crate::palette::rows::{Pick, ROWS_PER_GROUP};
use crate::palette::text_rows::{Instead, Message};
use crate::palette::text_search::{News, Search, ShownText, Started, lines_of_yours};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const SWITCH_HEIGHT: Pixels = px(26.);
const BELOW_THE_SWITCHES: Pixels = px(16.);
const ABOVE_THE_SWITCHES: Pixels = px(-1.);
const WRONG_PATTERN_HEIGHT: Pixels = px(46.);
const MESSAGE_HEIGHT: Pixels = px(76.);
const SIDE: Pixels = px(18.);

pub(super) fn switches_height() -> Pixels {
    ABOVE_THE_SWITCHES + SWITCH_HEIGHT + BELOW_THE_SWITCHES
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Switches {
    match_case: bool,
    whole_word: bool,
    is_pattern: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Switch {
    MatchCase,
    WholeWord,
    Pattern,
}

impl Switch {
    const ALL: [Switch; 3] = [Switch::MatchCase, Switch::WholeWord, Switch::Pattern];

    fn label(self) -> &'static str {
        match self {
            Switch::MatchCase => text::MATCH_CASE,
            Switch::WholeWord => text::WHOLE_WORD,
            Switch::Pattern => text::PATTERN,
        }
    }

    fn id(self) -> &'static str {
        match self {
            Switch::MatchCase => "text-search-match-case",
            Switch::WholeWord => "text-search-whole-word",
            Switch::Pattern => "text-search-pattern",
        }
    }
}

impl Switches {
    fn state_of(&mut self, switch: Switch) -> &mut bool {
        match switch {
            Switch::MatchCase => &mut self.match_case,
            Switch::WholeWord => &mut self.whole_word,
            Switch::Pattern => &mut self.is_pattern,
        }
    }

    fn query(self, text: String) -> TextQuery {
        TextQuery {
            text,
            match_case: self.match_case,
            whole_word: self.whole_word,
            is_pattern: self.is_pattern,
        }
    }
}

impl PaletteView {
    pub fn search_text(&mut self, window: &mut Window, cx: &mut Context<PaletteView>) {
        if self.switches.is_some() {
            return;
        }
        self.switches = Some(Switches::default());
        self.folder_list = None;
        self.field.update(cx, |field, cx| {
            field.set_placeholder(text::TEXT_SEARCH, window, cx);
            field.focus(window, cx);
        });
        self.query_changed(cx);
    }

    fn turn(&mut self, switch: Switch, window: &mut Window, cx: &mut Context<PaletteView>) {
        if let Some(switches) = &mut self.switches {
            let is_on = switches.state_of(switch);
            *is_on = !*is_on;
        }
        self.field.update(cx, |field, cx| field.focus(window, cx));
        self.query_changed(cx);
    }

    pub(super) fn look_for_the_text(&mut self, cx: &mut Context<PaletteView>) {
        let typed = self.field.read(cx).value().to_string();
        let linked = self.linked(cx);
        let session = self.session_to_search(cx).cloned();
        let query = match self.switches {
            Some(switches) => switches.query(typed),
            None => Switches::default().query(typed.trim().to_string()),
        };
        let most = match self.switches {
            Some(_) => MAX_FOUND_LINES,
            None => ROWS_PER_GROUP,
        };
        match session {
            None => self.text.show_instead(ShownText::NoSession),
            Some(_) if !linked => self.text.show_instead(ShownText::WaitForTakod),
            Some(_) if query.text.is_empty() => self.text.show_instead(ShownText::Nothing),
            Some(session) => match query.check() {
                Err(wrong) => self.text.show_instead(ShownText::WrongPattern(wrong)),
                Ok(()) => {
                    let search = Search {
                        session: session.session,
                        query,
                        most,
                    };
                    self.text.want(search, &session.folders);
                }
            },
        }
        if linked {
            self.ask_for_the_text(cx);
        }
    }

    pub(super) fn session_to_search<'a>(&self, cx: &'a App) -> Option<&'a SessionSummary> {
        let connection = self.connection.read(cx);
        connection.session_to_search(self.session.as_ref())
    }

    fn ask_for_the_text(&mut self, cx: &mut Context<PaletteView>) {
        let Some(search) = self.text.next_call() else {
            return;
        };
        let texts = self
            .session_view
            .as_ref()
            .map(|view| view.read(cx).editor().read(cx))
            .map(|editor| editor.unsaved_texts(&search.session, cx))
            .unwrap_or_default();
        let folders = self
            .connection
            .read(cx)
            .session(&search.session)
            .map(|session| session.folders.clone())
            .unwrap_or_default();
        let skip = texts.iter().map(|yours| yours.real_path.clone()).collect();
        let params = search.params(skip);
        let asking = self
            .connection
            .update(cx, |connection, cx| connection.search_text(params, cx));
        let yours = cx.background_spawn(async move { lines_of_yours(&texts, &search, &folders) });
        cx.spawn(async move |palette, cx| {
            let answer = asking.await;
            let yours = yours.await;
            let started = answer.map(|answer| Started {
                search: answer.search,
                yours,
            });
            palette
                .update(cx, |palette, cx| palette.text_answered(started, cx))
                .ok();
        })
        .detach();
    }

    fn text_answered(&mut self, answer: Result<Started, CallError>, cx: &mut Context<PaletteView>) {
        let news = self.text.answer(answer);
        self.ask_for_the_text(cx);
        self.show_the_news(news, cx);
    }

    pub(super) fn heard_of_text(&mut self, found: TextFound, cx: &mut Context<PaletteView>) {
        let news = self.text.hear(found);
        self.show_the_news(news, cx);
    }

    fn show_the_news(&mut self, news: News, cx: &mut Context<PaletteView>) {
        if news == News::None {
            return;
        }
        if news == News::New {
            self.colors.borrow_mut().forget_the_lines();
        }
        self.make_highlighters(cx);
        if news == News::New && self.switches.is_some() {
            self.you_picked_the_row = false;
            self.list_rows(cx);
            self.selected = self.first_row();
            self.scroll.to_the_top();
            cx.notify();
        } else {
            self.list_rows_again(cx);
        }
        if self.enter_waits_for_text && self.text.has_the_newest() {
            self.open_the_first_line(cx);
        }
    }

    fn make_highlighters(&self, cx: &mut Context<PaletteView>) {
        let ShownText::Found(found) = self.text.shown() else {
            return;
        };
        let paths = found.files.iter().map(|file| file.path_in_folder.as_path());
        let grammars = self.colors.borrow_mut().new_grammars(paths);
        if grammars.is_empty() {
            return;
        }
        let making = cx.background_spawn(async move { highlighters(grammars) });
        cx.spawn(async move |palette, cx| {
            let made = making.await;
            palette
                .update(cx, |palette, cx| {
                    palette.colors.borrow_mut().use_highlighters(made);
                    cx.notify();
                })
                .ok();
        })
        .detach();
    }

    fn open_the_first_line(&mut self, cx: &mut Context<PaletteView>) {
        if let Some(Pick::Text(line)) = self.selected_row().map(|row| &row.pick) {
            let file = line.to_open();
            self.enter_waits_for_text = false;
            self.open_file(file, cx);
        }
    }

    pub(super) fn waits_for_the_newest_text(&mut self) -> bool {
        let waits =
            self.switches.is_some() && !self.you_picked_the_row && !self.text.has_the_newest();
        self.enter_waits_for_text = waits;
        waits
    }

    pub(super) fn try_the_text_again(&mut self, cx: &mut Context<PaletteView>) {
        self.text.search_again();
        self.look_for_the_text(cx);
        self.list_rows_again(cx);
    }

    pub(super) fn shows_a_line_below_the_switches(&self) -> bool {
        let is_wrong = matches!(self.instead_of_rows, Some(Instead::WrongPattern(_)));
        self.switches.is_some() && !is_wrong
    }

    pub(super) fn stop_the_text_search(&mut self, cx: &mut App) {
        if let Some(stop) = self.text.that_stops_the_last_one() {
            let params = stop.params(Vec::new());
            self.connection
                .update(cx, |connection, cx| connection.search_text(params, cx))
                .detach();
        }
    }

    pub(super) fn window_activated(&mut self, cx: &mut Context<PaletteView>) {
        if self.text.is_unfinished() {
            self.try_the_text_again(cx);
        }
    }

    pub(super) fn render_switches(
        &self,
        mut switches: Switches,
        cx: &Context<PaletteView>,
    ) -> impl IntoElement {
        div()
            .debug_selector(|| "text-search-switches".to_string())
            .flex()
            .flex_none()
            .gap(px(6.))
            .mt(ABOVE_THE_SWITCHES)
            .h(SWITCH_HEIGHT)
            .px(SIDE)
            .children(Switch::ALL.map(|switch| {
                let is_on = *switches.state_of(switch);
                render_switch(switch, is_on, cx).on_click(
                    cx.listener(move |palette, _, window, cx| palette.turn(switch, window, cx)),
                )
            }))
    }
}

fn render_switch(switch: Switch, is_on: bool, cx: &Context<PaletteView>) -> Stateful<Div> {
    let palette = cx.palette();
    let pill = div()
        .id(switch.id())
        .debug_selector(move || switch.id().to_string())
        .role(Role::Switch)
        .aria_label(switch.label())
        .aria_toggled(if is_on { Toggled::True } else { Toggled::False })
        .cursor_pointer()
        .flex()
        .flex_none()
        .items_center()
        .h(SWITCH_HEIGHT)
        .px(px(9.))
        .rounded_full()
        .border_1()
        .child(switch.label());
    if is_on {
        pill.text_role(TextRole::Button, cx)
            .text_color(hsla(palette.text))
            .bg(hsla(palette.fill))
            .border_color(hsla(palette.tako_blue_text))
    } else {
        pill.text_role(TextRole::Detail, cx)
            .text_color(hsla(palette.label))
            .border_color(hsla(palette.border))
    }
}

pub(super) fn below_the_switches(cx: &Context<PaletteView>) -> impl IntoElement {
    div()
        .flex_none()
        .h(BELOW_THE_SWITCHES)
        .border_b_1()
        .border_color(hsla(cx.palette().border))
}

pub(super) fn render_wrong_pattern(error: String, cx: &Context<PaletteView>) -> impl IntoElement {
    div()
        .debug_selector(|| "text-search-wrong-pattern".to_string())
        .flex_none()
        .h(WRONG_PATTERN_HEIGHT)
        .px(SIDE)
        .pt(px(10.))
        .truncate()
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(cx.palette().error))
        .child(error)
}

pub(super) fn render_message(message: Message, cx: &Context<PaletteView>) -> impl IntoElement {
    let palette = cx.palette();
    div()
        .debug_selector(|| "text-search-message".to_string())
        .flex()
        .flex_col()
        .flex_none()
        .gap(px(5.))
        .h(MESSAGE_HEIGHT)
        .px(SIDE)
        .pt(px(20.))
        .child(
            div()
                .truncate()
                .text_role(TextRole::Body, cx)
                .text_color(hsla(palette.text))
                .child(message.title),
        )
        .children(message.detail.map(|detail| {
            div()
                .truncate()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.muted))
                .child(detail)
        }))
}

pub(super) fn footer_hints(has_a_row: bool) -> Vec<&'static str> {
    if has_a_row {
        vec![labels::MOVE_HINT, labels::OPEN_HINT]
    } else {
        vec![text::CLOSE_HINT]
    }
}
