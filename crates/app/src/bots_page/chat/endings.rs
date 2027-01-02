use std::env;

use gpui::{
    AnyElement, App, Context, Div, InteractiveElement, IntoElement, ParentElement, Stateful,
    StatefulInteractiveElement, Styled, div, px,
};
use gpui_component::{Icon, IconName};
use tako_protocol::agent::shown_name;
use tako_protocol::bot::{Bot, BotRun, BotRunState};
use tako_terminal::visible;

use crate::bots_page::list::face_of;
use crate::bots_page::{BotsPage, labels};
use crate::labels::{OPEN_FILE, home_path};
use crate::markdown::markdown;
use crate::parts::error_line::error_box_with_buttons_at_the_left;
use crate::parts::face::face;
use crate::pull_requests::draw::{buttons, main_button, note, other_button};
use crate::theme::palette::Color;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const FACE: f32 = 20.;

impl BotsPage {
    pub(super) fn end_of(
        &self,
        bot: &Bot,
        run: &BotRun,
        cx: &Context<BotsPage>,
    ) -> Option<AnyElement> {
        let how = match run.state {
            BotRunState::Working => return None,
            BotRunState::Stuck => self.stuck_card(bot, run, cx),
            BotRunState::Done => self.report_card(run, cx),
            BotRunState::Failed => self.failed_box(bot, run, cx),
            BotRunState::Stopped => self.stopped_card(run, cx),
        };
        let shown = div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(how)
            .children(self.changed_settings_card(bot, run, cx));
        Some(shown.into_any_element())
    }

    fn stuck_card(&self, bot: &Bot, run: &BotRun, cx: &Context<BotsPage>) -> Div {
        let palette = cx.palette();
        let why = run.why.as_deref().unwrap_or_default();
        let (title, text) = match &run.question {
            Some(question) => (labels::is_stuck(&bot.id), visible(&question.text)),
            None => labels::stopped_by_itself(&bot.id, &visible(why)),
        };
        let title = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(face(&bot.id, face_of(bot), FACE, cx))
            .child(
                div()
                    .text_role(TextRole::Label, cx)
                    .text_color(hsla(palette.soon))
                    .child(title),
            );
        let id = bot.id.clone();
        let stop = other_button("stop-the-stuck-bot", labels::STOP_THE_BOT, cx)
            .on_click(cx.listener(move |page, _, _, cx| page.stop(id.clone(), cx)));
        let hint = |text, color| note(text, color, cx).text_role(TextRole::Small, cx);
        let (answers, below) = match &run.question {
            Some(question) => {
                let choices = self.choices(bot, &question.choices, cx);
                let saves_it = hint(labels::SAVES_IT, palette.faint);
                (buttons().children(choices).child(stop), Some(saves_it))
            }
            None => {
                let go_on = buttons().child(self.go_on_button(bot, cx)).child(stop);
                (go_on.child(hint(labels::OR_WRITE, palette.muted)), None)
            }
        };
        let can_answer = self.chat.older.is_none();
        yellow_card(cx)
            .debug_selector(|| "bot-is-stuck".to_string())
            .child(title)
            .child(message(text, cx))
            .children(can_answer.then(|| answers.flex_wrap()))
            .children(below.filter(|_| can_answer))
            .children(self.blocked_box(run, cx))
    }

    fn choices(&self, bot: &Bot, choices: &[String], cx: &Context<BotsPage>) -> Vec<Stateful<Div>> {
        const IDS: [&str; 6] = [
            "choice-0", "choice-1", "choice-2", "choice-3", "choice-4", "choice-5",
        ];
        let shown = IDS.iter().zip(choices);
        let shown = shown.map(|(id, choice)| {
            let (bot, answer) = (bot.id.clone(), choice.clone());
            other_button(id, visible(choice), cx).on_click(cx.listener(
                move |page, _, window, cx| {
                    page.send(bot.clone(), answer.clone(), None, window, cx);
                },
            ))
        });
        shown.collect()
    }

    fn go_on_button(&self, bot: &Bot, cx: &Context<BotsPage>) -> Stateful<Div> {
        let bot = bot.id.clone();
        main_button("go-on", labels::GO_ON, cx).on_click(cx.listener(move |page, _, window, cx| {
            let text = labels::SAYS_GO_ON.to_string();
            page.send(bot.clone(), text, None, window, cx);
        }))
    }

    fn report_card(&self, run: &BotRun, cx: &Context<BotsPage>) -> Div {
        let palette = cx.palette();
        let check = Icon::new(IconName::Check)
            .size(px(14.))
            .text_color(hsla(palette.success));
        let title = div().flex().items_center().gap(px(9.)).child(check).child(
            div()
                .text_role(TextRole::Label, cx)
                .text_color(hsla(palette.success))
                .child(labels::done_in(run)),
        );
        let report = run.report.clone().unwrap_or_default();
        let report = markdown("bot-report", report)
            .selectable(true)
            .text_role(TextRole::Message, cx)
            .text_color(hsla(palette.text));
        let pull_request = run.work.as_ref().and_then(|work| work.pull_request.clone());
        let pull_request = pull_request.map(|url| {
            other_button("open-the-pull-request", labels::open_pull_request(&url), cx)
                .on_click(move |_, _, cx| cx.open_url(&url))
        });
        let changes = self.show_the_changes_button(run, cx);
        let has_buttons = pull_request.is_some() || changes.is_some();
        card(cx)
            .debug_selector(|| "bot-report".to_string())
            .child(title)
            .child(report)
            .children(problems(run, cx))
            .children(self.blocked_box(run, cx))
            .children(has_buttons.then(|| buttons().children(pull_request).children(changes)))
    }

    fn failed_box(&self, bot: &Bot, run: &BotRun, cx: &Context<BotsPage>) -> Div {
        let why = visible(run.why.as_deref().unwrap_or_default());
        let text = div()
            .flex()
            .flex_col()
            .gap(px(3.))
            .child(
                div()
                    .text_role(TextRole::Button, cx)
                    .child(labels::failed(&bot.id)),
            )
            .child(why);
        let (ask, error) = self.ask_about_the_run(bot, run, cx);
        let text = text.children(error);
        div()
            .debug_selector(|| "bot-failed".to_string())
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(error_box_with_buttons_at_the_left(text, vec![ask], cx))
            .children(problems(run, cx))
            .children(self.blocked_box(run, cx))
    }

    fn stopped_card(&self, run: &BotRun, cx: &Context<BotsPage>) -> Div {
        let why = run.why.as_deref().unwrap_or(labels::YOU_STOPPED_IT);
        div()
            .debug_selector(|| "bot-stopped".to_string())
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(note(visible(why), cx.palette().muted, cx))
            .children(problems(run, cx))
            .children(self.blocked_box(run, cx))
    }

    fn changed_settings_card(
        &self,
        bot: &Bot,
        run: &BotRun,
        cx: &Context<BotsPage>,
    ) -> Option<Div> {
        let first = run.config_changes.first()?;
        bot.paused.as_ref().filter(|_| self.chat.older.is_none())?;
        let palette = cx.palette();
        let agent = self.agent_of_the_run(cx);
        let home = env::home_dir();
        let changes = run.config_changes.iter().map(|change| {
            div()
                .flex()
                .gap(px(8.))
                .text_role(TextRole::MonoSmall, cx)
                .child(
                    div()
                        .flex_none()
                        .text_color(hsla(palette.text))
                        .child(visible(&home_path(&change.file, home.as_deref()))),
                )
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_color(hsla(palette.muted))
                        .child(visible(&labels::what_changed_in(change))),
                )
        });
        let file = first.file.clone();
        let open = main_button("open-the-agents-file", OPEN_FILE, cx)
            .on_click(move |_, _, cx| cx.open_with_system(&file));
        let id = bot.id.clone();
        let start = other_button("start-it-again", labels::START_AGAIN, cx)
            .on_click(cx.listener(move |page, _, _, cx| page.start(id.clone(), cx)));
        let shown = yellow_card(cx)
            .debug_selector(|| "bot-changed-settings".to_string())
            .child(
                div()
                    .text_role(TextRole::Label, cx)
                    .text_color(hsla(palette.soon))
                    .child(labels::changed_settings(&bot.id, agent.as_deref())),
            )
            .children(changes)
            .child(note(labels::TAKE_IT_BACK, palette.muted, cx))
            .child(buttons().child(open).child(start));
        Some(shown)
    }

    fn agent_of_the_run(&self, cx: &App) -> Option<String> {
        let agent = &self.live_run(cx)?.info().arms.first()?.agent;
        let agents = self.connection.read(cx).agents();
        Some(visible(shown_name(agents, agent)))
    }
}

fn problems(run: &BotRun, cx: &App) -> Vec<Div> {
    let color = cx.palette().soon;
    let problems = run.problems.iter().map(|problem| visible(problem));
    problems.map(|problem| note(problem, color, cx)).collect()
}

fn message(text: String, cx: &App) -> Div {
    div()
        .text_role(TextRole::Message, cx)
        .text_color(hsla(cx.palette().text))
        .child(text)
}

fn box_in(border: Color, fill: Color) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .px(px(16.))
        .py(px(14.))
        .rounded(px(10.))
        .border_1()
        .border_color(hsla(border))
        .bg(hsla(fill))
}

fn card(cx: &App) -> Div {
    let palette = cx.palette();
    box_in(palette.border, palette.background)
}

fn yellow_card(cx: &App) -> Div {
    let palette = cx.palette();
    let border = palette.soon_border.mix(palette.soon_box, 0.5);
    box_in(border, palette.soon_box)
}
