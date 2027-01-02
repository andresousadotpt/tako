use std::collections::BTreeSet;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, Div, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};
use tako_protocol::bot::{BotRun, Refusal};
use tako_terminal::visible;

use super::is_the_same_run;
use crate::bots_page::{BotsPage, labels};
use crate::parts::button::{NamedButton, is_a_stop_for_tab};
use crate::parts::check_box::{CheckBoxState, check_box};
use crate::pull_requests::draw::{gray_button, main_button, note};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

impl BotsPage {
    pub(super) fn blocked_box(&self, run: &BotRun, cx: &Context<BotsPage>) -> Option<Div> {
        if run.refusals.is_empty() {
            return None;
        }
        let palette = cx.palette();
        let refusals = run.refusals.iter().enumerate();
        let rows = refusals.map(|(place, refusal)| self.blocked_row(place, refusal, cx));
        let can_allow = run.refusals.iter().any(|one| !one.allowed_by.is_empty());
        let foot = (can_allow && self.chat.older.is_none()).then(|| self.allow_line(run, cx));
        let shown = div()
            .debug_selector(|| "what-tako-blocked".to_string())
            .flex()
            .flex_col()
            .gap(px(8.))
            .px(px(12.))
            .py(px(10.))
            .rounded(px(8.))
            .border_1()
            .border_color(hsla(palette.border))
            .bg(hsla(palette.subtle))
            .child(
                div()
                    .text_role(TextRole::Button, cx)
                    .text_color(hsla(palette.text))
                    .child(labels::blocked(run.refusals.len())),
            )
            .children(rows)
            .children(foot);
        Some(shown)
    }

    fn blocked_row(&self, place: usize, refusal: &Refusal, cx: &Context<BotsPage>) -> AnyElement {
        let palette = cx.palette();
        let what = visible(&refusal.what);
        let can_allow = !refusal.allowed_by.is_empty() && self.chat.older.is_none();
        let is_picked = self.chat.allowed.contains(&refusal.what);
        let state = match (can_allow, is_picked) {
            (false, _) => CheckBoxState::CantBeOn,
            (true, true) => CheckBoxState::On,
            (true, false) => CheckBoxState::Off,
        };
        let text = |text: String, color| {
            div()
                .min_w_0()
                .truncate()
                .text_role(TextRole::MonoSmall, cx)
                .text_color(hsla(color))
                .child(text)
        };
        let rule = if !refusal.allowed_by.is_empty() {
            let rules = text(visible(&refusal.allowed_by.join(", ")), palette.muted);
            let allow = note(labels::ALLOW, palette.muted, cx).flex_none();
            div()
                .flex()
                .items_center()
                .gap(px(7.))
                .child(allow)
                .child(rules)
        } else {
            note(labels::NO_RULE, palette.muted, cx)
        };
        let picked = refusal.what.clone();
        let row = div().id(("blocked", place)).button_named(what.clone());
        let row = row
            .debug_selector(move || format!("blocked-{place}"))
            .flex()
            .items_center()
            .gap(px(10.))
            .child(check_box(("allow-it", place), state, cx))
            .child(text(what, palette.text).flex_1())
            .child(rule.w(px(246.)).min_w_0());
        if !can_allow {
            return row.into_any_element();
        }
        is_a_stop_for_tab(row)
            .cursor_pointer()
            .on_click(cx.listener(move |page, _, _, cx| {
                if !page.chat.allowed.remove(&picked) {
                    page.chat.allowed.insert(picked.clone());
                }
                cx.notify();
            }))
            .into_any_element()
    }

    fn allow_line(&self, run: &BotRun, cx: &Context<BotsPage>) -> Div {
        let is_picked = |one: &&Refusal| self.chat.allowed.contains(&one.what);
        let picked: Vec<&Refusal> = run.refusals.iter().filter(is_picked).collect();
        let rules: BTreeSet<&String> = picked.iter().flat_map(|one| &one.allowed_by).collect();
        let picked: Vec<String> = picked.iter().map(|one| one.what.clone()).collect();
        let button = if picked.is_empty() {
            gray_button("allow-and-run", labels::ALLOW_AND_RUN, cx)
        } else {
            let run = run.run.clone();
            main_button("allow-and-run", labels::ALLOW_AND_RUN, cx).on_click(cx.listener(
                move |page, _, _, cx| page.allow_and_run(run.clone(), picked.clone(), cx),
            ))
        };
        div()
            .flex()
            .items_center()
            .gap(px(13.))
            .mt(px(3.))
            .child(button)
            .when(!rules.is_empty(), |line| {
                line.child(note(
                    labels::adds_rules(rules.len()),
                    cx.palette().muted,
                    cx,
                ))
            })
    }

    fn allow_and_run(
        &mut self,
        run: tako_protocol::types::SessionId,
        what: Vec<String>,
        cx: &mut Context<BotsPage>,
    ) {
        let Some(bot) = self.selected_bot().filter(|bot| is_the_same_run(bot, &run)) else {
            return;
        };
        let bot = bot.id.clone();
        let starting = self.connection.update(cx, |connection, cx| {
            connection.allow_and_run_bot(run, what, cx)
        });
        self.say_if_it_fails(bot, "allow it", starting, cx);
    }
}
