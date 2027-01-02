use gpui::{
    App, Context, Div, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled,
    Window, div, px,
};
use tako_protocol::bot::setup::{BotChange, BotRules};
use tako_protocol::bot::{Bot, BotFields};
use tako_terminal::visible;

use super::draw::{SIDE, rows, section};
use super::{Setting, labels};
use crate::bots_page::{BotsPage, OpenSettingsAt};
use crate::parts::button::text_button;
use crate::pull_requests::draw::{blue_text, note};
use crate::settings_page::sections::Section;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const ANSWER_WIDTH: f32 = 40.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Answer {
    Allow,
    Ask,
    Deny,
}

impl Answer {
    const ALL: [Answer; 3] = [Answer::Allow, Answer::Ask, Answer::Deny];

    pub const fn label(self) -> &'static str {
        match self {
            Answer::Allow => "Allow",
            Answer::Ask => "Ask",
            Answer::Deny => "Deny",
        }
    }

    pub fn of(self, rules: &mut BotRules) -> &mut Vec<String> {
        match self {
            Answer::Allow => &mut rules.allow,
            Answer::Ask => &mut rules.ask,
            Answer::Deny => &mut rules.deny,
        }
    }
}

fn without(rules: &BotRules, answer: Answer, rule: &str) -> BotRules {
    let mut left = rules.clone();
    answer.of(&mut left).retain(|one| one != rule);
    left
}

impl BotsPage {
    pub(super) fn rules_setting(
        &self,
        bot: &Bot,
        fields: &BotFields,
        window: &Window,
        cx: &Context<BotsPage>,
    ) -> Div {
        let each = Answer::ALL.into_iter().flat_map(|answer| {
            let rules = answer.of(&mut fields.permissions.clone()).clone();
            rules.into_iter().map(move |rule| (answer, rule))
        });
        let each = each.enumerate();
        let each: Vec<Div> = each
            .map(|(place, (answer, rule))| {
                let left = without(&fields.permissions, answer, &rule);
                self.rule_row(place, answer, &rule, left, cx)
            })
            .collect();
        let others = blue_text("your-other-rules", labels::YOUR_OTHER_RULES, cx)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(OpenSettingsAt(Section::AgentsAndModels))));
        let writes_one = self.settings.new_rule.is_some();
        let trouble = self.why_it_isnt_saved(&bot.id, Setting::Rules, cx);
        let each = each.into_iter().chain([self.new_rule_row(bot, window, cx)]);
        section(labels::RULES, cx)
            .child(rows(each, cx))
            .children(trouble.filter(|_| !writes_one))
            .child(note(labels::RULES_ADD_UP, cx.palette().muted, cx))
            .child(div().flex().child(others))
    }

    fn rule_row(
        &self,
        place: usize,
        answer: Answer,
        rule: &str,
        left: BotRules,
        cx: &Context<BotsPage>,
    ) -> Div {
        let remove = text_button(
            div().id(("remove-rule", place)),
            labels::REMOVE_THE_RULE,
            cx,
        )
        .debug_selector(move || format!("remove-rule-{place}"))
        .text_color(hsla(cx.palette().muted))
        .child("×")
        .on_click(cx.listener(move |page, _, _, cx| {
            page.change(Setting::Rules, BotChange::Permissions(left.clone()), cx)
        }));
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .px(px(SIDE))
            .py(px(8.))
            .child(answer_word(answer, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_role(TextRole::Mono, cx)
                    .text_color(hsla(cx.palette().text))
                    .child(visible(rule)),
            )
            .child(remove)
    }
}

fn answer_word(answer: Answer, cx: &App) -> Div {
    let palette = cx.palette();
    let color = match answer {
        Answer::Allow => palette.success,
        Answer::Ask => palette.soon,
        Answer::Deny => palette.error,
    };
    div()
        .flex_none()
        .w(px(ANSWER_WIDTH))
        .text_role(TextRole::Button, cx)
        .text_color(hsla(color))
        .child(answer.label())
}
