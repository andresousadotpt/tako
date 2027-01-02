use gpui::{
    App, AppContext, Context, Div, Entity, InteractiveElement, KeyDownEvent, ParentElement,
    StatefulInteractiveElement, Styled, Subscription, Window, div, px,
};
use gpui_component::input::{InputEvent, InputState};
use tako_protocol::bot::Bot;
use tako_protocol::bot::setup::{BotChange, BotRules};
use tako_protocol::rule::looks_like_a_rule;

use super::draw::SIDE;
use super::rules::Answer;
use super::{Setting, fields_of, labels};
use crate::bots_page::{BotsPage, labels as page_labels};
use crate::parts::field::one_line;
use crate::parts::segments::{segment, segments};
use crate::pull_requests::draw::{
    blue_text, buttons, gray_button, main_button, note, other_button,
};
use crate::theme::TakoTheme;
use crate::theme::type_scale::TextRole;

pub(super) struct NewRule {
    answer: Answer,
    text: Entity<InputState>,
    _changes: Subscription,
}

fn with(rules: &BotRules, answer: Answer, rule: String) -> BotRules {
    let mut more = rules.clone();
    let list = answer.of(&mut more);
    if !list.contains(&rule) {
        list.push(rule);
    }
    more
}

impl NewRule {
    fn rule(&self, cx: &App) -> String {
        self.text.read(cx).value().trim().to_string()
    }
}

impl BotsPage {
    pub(in crate::bots_page) fn write_a_rule(
        &mut self,
        window: &mut Window,
        cx: &mut Context<BotsPage>,
    ) {
        let text = cx.new(|cx| InputState::new(window, cx));
        let changes = cx.subscribe(&text, |page, _, event, cx| match event {
            InputEvent::Change => cx.notify(),
            InputEvent::PressEnter { .. } => page.add_the_rule(cx),
            _ => {}
        });
        text.update(cx, |text, cx| text.focus(window, cx));
        self.settings.trouble = None;
        self.settings.new_rule = Some(NewRule {
            answer: Answer::Allow,
            text,
            _changes: changes,
        });
        cx.notify();
    }

    #[cfg(test)]
    pub(in crate::bots_page) fn write_this_rule(
        &mut self,
        rule: &str,
        window: &mut Window,
        cx: &mut Context<BotsPage>,
    ) {
        self.write_a_rule(window, cx);
        let new = self.settings.new_rule.as_ref().expect("no rule is open");
        let (text, rule) = (new.text.clone(), rule.to_string());
        text.update(cx, |text, cx| text.set_value(rule, window, cx));
    }

    fn write_no_rule(&mut self, cx: &mut Context<BotsPage>) {
        self.settings.new_rule = None;
        self.settings.trouble = None;
        cx.notify();
    }

    fn answer_with(&mut self, answer: Answer, cx: &mut Context<BotsPage>) {
        if let Some(rule) = &mut self.settings.new_rule {
            rule.answer = answer;
        }
        cx.notify();
    }

    fn add_the_rule(&mut self, cx: &mut Context<BotsPage>) {
        let fields = self.selected_bot().and_then(fields_of);
        let (Some(new), Some(fields)) = (&self.settings.new_rule, fields) else {
            return;
        };
        let rule = new.rule(cx);
        if looks_like_a_rule(&rule) {
            let rules = with(&fields.permissions, new.answer, rule);
            self.change(Setting::Rules, BotChange::Permissions(rules), cx);
        }
    }

    pub(super) fn new_rule_row(&self, bot: &Bot, window: &Window, cx: &Context<BotsPage>) -> Div {
        let line = div().flex().flex_col().px(px(SIDE)).py(px(10.));
        let Some(new) = &self.settings.new_rule else {
            let add = blue_text("write-a-rule", labels::PLUS_RULE, cx)
                .on_click(cx.listener(|page, _, window, cx| page.write_a_rule(window, cx)));
            return line.child(div().flex().child(add));
        };
        let palette = cx.palette();
        let each = [
            (Answer::Allow, "new-rule-allows"),
            (Answer::Deny, "new-rule-denies"),
        ];
        let each = each.map(|(answer, id)| {
            segment(id, answer.label(), new.answer == answer, cx)
                .on_click(cx.listener(move |page, _, _, cx| page.answer_with(answer, cx)))
        });
        let text = one_line("text-of-the-rule", &new.text, TextRole::Mono, window, cx);
        let rule = new.rule(cx);
        let can_read = looks_like_a_rule(&rule);
        let hint = if can_read || rule.is_empty() {
            note(labels::A_RULE_STARTS_WITH, palette.muted, cx)
        } else {
            note(labels::CANT_READ_THE_RULE, palette.soon, cx)
                .debug_selector(|| "cant-read-the-rule".to_string())
        };
        let cancel = other_button("write-no-rule", page_labels::CANCEL, cx)
            .on_click(cx.listener(|page, _, _, cx| page.write_no_rule(cx)));
        let add = if can_read && !self.settings.is_saving {
            main_button("add-the-rule", labels::ADD, cx)
                .on_click(cx.listener(|page, _, _, cx| page.add_the_rule(cx)))
        } else {
            gray_button("add-the-rule", labels::ADD, cx)
        };
        line.gap(px(10.))
            .on_key_down(cx.listener(|page, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    page.write_no_rule(cx);
                }
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(segments(each, cx))
                    .child(text.flex_1()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .child(hint.min_w_0())
                    .child(buttons().flex_none().child(cancel).child(add)),
            )
            .children(self.why_it_isnt_saved(&bot.id, Setting::Rules, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rule_is_in_its_list_once() {
        let rules = BotRules {
            allow: vec!["read(docs/**)".to_string()],
            ..BotRules::default()
        };
        let same = with(&rules, Answer::Allow, "read(docs/**)".to_string());
        assert_eq!(same, rules);
        let more = with(&rules, Answer::Deny, "run(git push *)".to_string());
        assert_eq!(more.allow, rules.allow);
        assert_eq!(more.deny, ["run(git push *)"]);
    }
}
