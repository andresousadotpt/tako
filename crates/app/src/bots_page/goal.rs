use gpui::{
    App, Context, Div, InteractiveElement, ParentElement, Stateful, StatefulInteractiveElement,
    Styled, div, px,
};
use tako_protocol::agent::shown_name;
use tako_protocol::bot::{Bot, BotFields, BotRunState, SandboxCheck};
use tako_terminal::visible;

use super::{BotsPage, is_in, labels};
use crate::parts::repo_badge::{name_of_folder, name_of_repo};
use crate::pull_requests::draw::{main_button, note, other_button};
use crate::theme::palette::Color;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const YOUR_AGENT: &str = "your agent";

struct Pill {
    text: String,
    text_color: Color,
    fill: Color,
    dot: Color,
}

struct Note {
    text: String,
    color: Color,
}

impl BotsPage {
    pub(super) fn goal_card(&self, bot: &Bot, fields: &BotFields, cx: &Context<BotsPage>) -> Div {
        let palette = cx.palette();
        let title = div()
            .flex()
            .items_center()
            .justify_between()
            .h(px(20.))
            .child(
                div()
                    .text_role(TextRole::Button, cx)
                    .text_color(hsla(palette.muted))
                    .child(labels::GOAL),
            )
            .children(self.pill_of(bot, cx).map(|pill| draw_pill(pill, cx)));
        let Note { text, color } = self.note_of(bot, fields, cx);
        div()
            .debug_selector(|| "goal-card".to_string())
            .flex()
            .flex_col()
            .px(px(16.))
            .py(px(12.))
            .gap(px(4.))
            .rounded(px(10.))
            .border_1()
            .border_color(hsla(palette.border))
            .bg(hsla(palette.subtle))
            .child(title)
            .child(
                div()
                    .text_role(TextRole::Message, cx)
                    .text_color(hsla(palette.text))
                    .child(visible(&fields.goal)),
            )
            .child(
                note(text, color, cx)
                    .debug_selector(|| "goal-note".to_string())
                    .line_height(px(18.)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .mt(px(5.))
                    .child(self.chips_of(bot, fields, cx))
                    .child(self.button_of(bot, cx)),
            )
    }

    fn pill_of(&self, bot: &Bot, cx: &App) -> Option<Pill> {
        let palette = cx.palette();
        let run = bot.newest.as_ref();
        if let Some(run) = run.filter(|run| run.state == BotRunState::Working) {
            return Some(Pill {
                text: labels::working_for(run, &self.now()),
                text_color: palette.tako_blue_text,
                fill: palette.ice_strong,
                dot: palette.tako_blue_text,
            });
        }
        if !bot.on {
            return Some(Pill {
                text: labels::OFF.to_string(),
                text_color: palette.muted,
                fill: palette.fill,
                dot: palette.faint,
            });
        }
        bot.paused.as_ref().map(|_| Pill {
            text: labels::PAUSED.to_string(),
            text_color: palette.soon,
            fill: palette.soon_box,
            dot: palette.soon,
        })
    }

    fn note_of(&self, bot: &Bot, fields: &BotFields, cx: &App) -> Note {
        let palette = cx.palette();
        let now = self.now();
        let (plain, needs_you) = (
            |text: String| Note {
                text,
                color: palette.muted,
            },
            |text: String| Note {
                text,
                color: palette.soon,
            },
        );
        let run = bot.newest.as_ref();
        if let Some(run) = run.filter(|run| run.state == BotRunState::Working) {
            return plain(labels::why_it_works(&run.started_by));
        }
        if bot.waits_in_line {
            return plain(labels::STARTS_ON_ITS_OWN.to_string());
        }
        if !bot.on {
            return plain(match &bot.id.repo {
                Some(repo) => labels::came_with(&self.name_of(repo, cx)),
                None => labels::YOU_TURNED_IT_OFF.to_string(),
            });
        }
        if let Some(why) = &bot.paused {
            return needs_you(visible(why));
        }
        if let Some(cant) = &bot.cant_check {
            let why = visible(&cant.why);
            return needs_you(format!("{why} {}", labels::TRIES_AGAIN));
        }
        if self.has_no_sandbox() {
            return needs_you(labels::only_its_own_sandbox(&self.your_agent(cx)));
        }
        plain(labels::how_it_starts(&fields.trigger, run, &now))
    }

    fn has_no_sandbox(&self) -> bool {
        matches!(self.sandbox, Some(SandboxCheck::Missing { .. }))
    }

    fn your_agent(&self, cx: &App) -> String {
        let connection = self.connection.read(cx);
        let agent = connection
            .your_model()
            .and_then(|model| model.agent.as_ref());
        agent.map_or(YOUR_AGENT.to_string(), |agent| {
            visible(shown_name(connection.agents(), agent))
        })
    }

    pub(super) fn works_in(&self, bot: &Bot, fields: &BotFields, cx: &App) -> Option<String> {
        match (&bot.id.repo, fields.repos.first()) {
            (Some(repo), _) => Some(name_of_repo(repo, cx)),
            (None, Some(folder)) => Some(name_of_folder(folder.as_ref(), cx)),
            (None, None) => None,
        }
    }

    fn chips_of(&self, bot: &Bot, fields: &BotFields, cx: &App) -> Div {
        let palette = cx.palette();
        let repo = self.works_in(bot, fields, cx);
        let starts = labels::what_starts_it(&fields.trigger, repo.as_deref());
        let (id, sandbox, color) = if self.has_no_sandbox() {
            (
                "agent-sandbox-only",
                labels::AGENT_SANDBOX_ONLY,
                palette.soon,
            )
        } else {
            ("sandbox", labels::SANDBOX, palette.text_soft)
        };
        div()
            .flex()
            .flex_wrap()
            .min_w_0()
            .gap(px(6.))
            .child(chip(starts, palette.text_soft, cx))
            .child(chip(fields.mode.name().to_string(), palette.text_soft, cx))
            .child(chip(sandbox.to_string(), color, cx).debug_selector(move || id.to_string()))
    }

    fn button_of(&self, bot: &Bot, cx: &Context<BotsPage>) -> Stateful<Div> {
        let id = bot.id.clone();
        if is_in(bot, BotRunState::Working) || is_in(bot, BotRunState::Stuck) {
            return other_button("stop-the-bot", labels::STOP, cx)
                .on_click(cx.listener(move |page, _, _, cx| page.stop(id.clone(), cx)));
        }
        if !bot.on {
            return main_button("turn-it-on", labels::TURN_ON, cx)
                .on_click(cx.listener(move |page, _, _, cx| page.turn(id.clone(), true, cx)));
        }
        let label = match bot.paused {
            Some(_) => labels::START_AGAIN,
            None => labels::START_NOW,
        };
        main_button("start-the-bot", label, cx)
            .on_click(cx.listener(move |page, _, _, cx| page.start(id.clone(), cx)))
    }
}

fn draw_pill(pill: Pill, cx: &App) -> Div {
    div()
        .debug_selector(|| "bot-state".to_string())
        .flex()
        .flex_none()
        .items_center()
        .gap(px(5.))
        .h(px(20.))
        .px(px(9.))
        .rounded_full()
        .bg(hsla(pill.fill))
        .child(div().size(px(6.)).rounded_full().bg(hsla(pill.dot)))
        .child(
            div()
                .text_role(TextRole::Small, cx)
                .text_color(hsla(pill.text_color))
                .child(pill.text),
        )
}

fn chip(text: String, color: Color, cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .flex_none()
        .items_center()
        .h(px(22.))
        .px(px(9.))
        .rounded(px(6.))
        .border_1()
        .border_color(hsla(palette.border_strong))
        .bg(hsla(palette.background))
        .text_role(TextRole::Small, cx)
        .text_color(hsla(color))
        .child(text)
}
