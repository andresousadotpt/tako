use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Context, Div, InteractiveElement, IntoElement, ParentElement, Stateful,
    StatefulInteractiveElement, Styled, div, px,
};
use tako_app::transcript::Entry;
use tako_protocol::bot::{Bot, BotContent, BotRun, BotRunState};
use tako_terminal::visible;

use crate::bots_page::{BotsPage, labels};
use crate::markdown::markdown;
use crate::parts::button::{NamedButton, is_a_stop_for_tab};
use crate::parts::working::working;
use crate::pull_requests::draw::{blue_text, buttons, main_button, note, other_button};
use crate::theme::palette::Color;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const IN_A_ROW: usize = 7;
const WIDTH: f32 = 616.;
const MARK: f32 = 14.;
const AFTER_THE_MARK: f32 = 10.;
const SIDE: f32 = 13.;
const CORNER: f32 = 9.;

impl BotsPage {
    pub(in crate::bots_page) fn runs(&self, bot: &Bot, cx: &Context<BotsPage>) -> Stateful<Div> {
        let runs = &self.runs;
        let cant_list = runs.cant_list.clone().map(|why| {
            note(why, cx.palette().error, cx).debug_selector(|| "cant-list-the-runs".to_string())
        });
        let is_read = runs.reading.is_some() && runs.cant_list.is_none();
        let shown = match runs.newest_first.is_empty() {
            false => Some(self.run_list(cx)),
            true if is_read && bot.newest.is_none() => Some(self.no_runs_yet(bot, cx)),
            true => None,
        };
        let column = div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .w_full()
            .max_w(px(WIDTH))
            .mx_auto()
            .children(cant_list)
            .children(shown);
        div()
            .id("bot-runs")
            .debug_selector(|| "bot-runs".to_string())
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p(px(24.))
            .child(column)
    }

    fn no_runs_yet(&self, bot: &Bot, cx: &App) -> Div {
        let palette = cx.palette();
        let text = match &bot.content {
            BotContent::Fields(fields) => labels::the_first_run(&fields.trigger, &self.now()),
            BotContent::Error(_) => String::new(),
        };
        box_of_rows(cx)
            .debug_selector(|| "no-runs-yet".to_string())
            .gap(px(4.))
            .px(px(15.))
            .py(px(12.))
            .child(
                div()
                    .text_role(TextRole::Label, cx)
                    .text_color(hsla(palette.text))
                    .child(labels::NO_RUNS_YET),
            )
            .child(note(text, palette.muted, cx))
    }

    fn run_list(&self, cx: &Context<BotsPage>) -> Div {
        let all = &self.runs.newest_first;
        let most = if self.runs.shows_all {
            all.len()
        } else {
            IN_A_ROW
        };
        let count = all.len().min(most);
        let rows = all.iter().take(most).enumerate();
        let rows = rows.map(|(place, run)| {
            self.run_row(place, run, cx)
                .when(place == 0, |row| row.rounded_t(px(CORNER)))
                .when(place + 1 == count, |row| row.rounded_b(px(CORNER)))
                .when(place > 0, |row| {
                    row.border_t_1().border_color(hsla(cx.palette().border))
                })
        });
        let show_all = (count < all.len()).then(|| {
            blue_text("show-all-runs", labels::show_all_runs(all.len()), cx)
                .on_click(cx.listener(|page, _, _, cx| page.show_all_runs(cx)))
        });
        let kept = (all.len() > IN_A_ROW).then(|| {
            div()
                .flex()
                .flex_col()
                .items_start()
                .gap(px(4.))
                .children(show_all)
                .child(note(labels::HOW_MANY_RUNS_STAY, cx.palette().muted, cx))
        });
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(box_of_rows(cx).children(rows))
            .children(kept)
    }

    fn run_row(&self, place: usize, run: &BotRun, cx: &Context<BotsPage>) -> Div {
        let palette = cx.palette();
        let now = self.now();
        let is_open = self.runs.open.as_ref() == Some(&run.run);
        let is_working = run.state == BotRunState::Working;
        let has_failed = run.state == BotRunState::Failed;
        let role = if is_open || is_working {
            TextRole::Label
        } else {
            TextRole::Body
        };
        let when = labels::when_it_started(run, &now);
        let why = labels::started_by(&run.started_by);
        let took = labels::how_long(run, &now).map(|took| {
            let color = if has_failed {
                palette.error
            } else {
                palette.muted
            };
            div()
                .flex_none()
                .text_role(TextRole::MonoSmall, cx)
                .text_color(hsla(color))
                .child(took)
        });
        let line = (!is_open).then(|| self.line_of_a_run(run, cx)).flatten();
        let text = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(2.))
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(px(AFTER_THE_MARK))
                    .child(
                        div()
                            .flex_none()
                            .text_role(role, cx)
                            .text_color(hsla(palette.text))
                            .child(when.clone()),
                    )
                    .child(note(why, palette.muted, cx).flex_1().min_w_0().truncate())
                    .children(took),
            )
            .children(line);
        let id = run.run.clone();
        let head = is_a_stop_for_tab(div().id(("bot-run", place)).button_named(when))
            .debug_selector(move || format!("bot-run-{place}"))
            .flex()
            .gap(px(AFTER_THE_MARK))
            .px(px(SIDE))
            .py(px(8.))
            .cursor_pointer()
            .on_click(cx.listener(move |page, _, _, cx| page.toggle_run(id.clone(), cx)))
            .child(mark(run.state, cx))
            .child(text);
        div()
            .flex()
            .flex_col()
            .when(is_working, |row| row.bg(hsla(palette.ice)))
            .child(head)
            .children(is_open.then(|| self.open_run(run, cx)))
    }

    fn line_of_a_run(&self, run: &BotRun, cx: &App) -> Option<Div> {
        let palette = cx.palette();
        let (text, color) = match run.state {
            BotRunState::Working => (self.what_it_does_now(run, cx)?, palette.tako_blue),
            BotRunState::Failed => (labels::why_it_ended(run), palette.error),
            BotRunState::Stuck => (labels::why_it_ended(run), palette.soon),
            BotRunState::Stopped => (labels::why_it_ended(run), palette.muted),
            BotRunState::Done => (labels::what_it_left(run), palette.muted),
        };
        Some(note(text, color, cx).truncate())
    }

    fn what_it_does_now(&self, run: &BotRun, cx: &App) -> Option<String> {
        let connection = self.connection.read(cx);
        let live = connection.live_sessions().session(&run.run)?;
        let own = &live.info().arms.first()?.arm;
        let entries = live.arm(own)?.transcript().entries();
        let newest = entries.iter().rev().find_map(|entry| match entry {
            Entry::Tool(tool) => Some(tool.title.as_str()),
            _ => None,
        });
        newest.map(visible)
    }

    fn open_run(&self, run: &BotRun, cx: &Context<BotsPage>) -> Div {
        let palette = cx.palette();
        let text: AnyElement = match &run.report {
            Some(report) => markdown(("run-report", 0_usize), report.clone())
                .selectable(true)
                .text_role(TextRole::Message, cx)
                .text_color(hsla(palette.text))
                .into_any_element(),
            None => note(labels::why_it_ended(run), palette.text, cx).into_any_element(),
        };
        let blocked = run.refusals.len();
        let blocked = (blocked > 0).then(|| note(labels::blocked(blocked), palette.muted, cx));
        let id = run.run.clone();
        let open = main_button("open-the-chat", labels::OPEN_THE_CHAT, cx)
            .on_click(cx.listener(move |page, _, _, cx| page.open_the_chat_of(&id, cx)));
        let pull_request = run.work.as_ref().and_then(|work| work.pull_request.clone());
        let pull_request = pull_request.map(|url| {
            let label = labels::open_pull_request(&url);
            other_button("open-its-pull-request", label, cx)
                .on_click(move |_, _, cx| cx.open_url(&url))
        });
        div()
            .debug_selector(|| "open-run".to_string())
            .flex()
            .flex_col()
            .gap(px(4.))
            .pl(px(SIDE + MARK + AFTER_THE_MARK))
            .pr(px(SIDE))
            .pb(px(18.))
            .child(div().pb(px(4.)).child(text))
            .child(note(labels::what_it_left(run), palette.muted, cx))
            .children(blocked)
            .child(
                buttons()
                    .pt(px(8.))
                    .child(open)
                    .children(pull_request)
                    .children(self.show_the_changes_button(run, cx)),
            )
    }

    pub(in crate::bots_page) fn old_run_bar(&self, cx: &Context<BotsPage>) -> Option<Div> {
        let run = self.chat.older.as_ref()?;
        let palette = cx.palette();
        let back = blue_text("back-to-now", labels::BACK_TO_NOW, cx)
            .on_click(cx.listener(|page, _, _, cx| page.back_to_now(cx)));
        let bar = div()
            .debug_selector(|| "old-run".to_string())
            .flex()
            .items_center()
            .justify_between()
            .w_full()
            .max_w(px(WIDTH))
            .mx_auto()
            .px(px(13.))
            .py(px(10.))
            .rounded(px(8.))
            .border_1()
            .border_color(hsla(palette.border))
            .bg(hsla(palette.subtle))
            .child(note(labels::you_read(run, &self.now()), palette.muted, cx))
            .child(back);
        Some(div().flex_none().px(px(24.)).pt(px(24.)).child(bar))
    }
}

fn box_of_rows(cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .flex_col()
        .rounded(px(CORNER + 1.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.background))
}

fn mark(state: BotRunState, cx: &App) -> Div {
    let palette = cx.palette();
    let sign = |sign: &'static str, color: Color| {
        div()
            .text_role(TextRole::Button, cx)
            .text_color(hsla(color))
            .child(sign)
            .into_any_element()
    };
    let shown: AnyElement = match state {
        BotRunState::Working => working(cx).into_any_element(),
        BotRunState::Done => sign("✓", palette.success),
        BotRunState::Failed => sign("✕", palette.error),
        BotRunState::Stuck => sign("?", palette.soon),
        BotRunState::Stopped => sign("–", palette.muted),
    };
    div()
        .flex()
        .flex_none()
        .justify_center()
        .w(px(MARK))
        .pt(px(1.))
        .child(shown)
}
