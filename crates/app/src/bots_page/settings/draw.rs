use gpui::{
    App, Context, Div, InteractiveElement, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use tako_protocol::bot::{Bot, BotFields, BotId};
use tako_terminal::visible;

use super::Setting;
use crate::bots_page::BotsPage;
use crate::pull_requests::draw::note;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const WIDTH: f32 = 616.;
pub(super) const SIDE: f32 = 15.;

impl BotsPage {
    pub(in crate::bots_page) fn settings_of(
        &self,
        bot: &Bot,
        fields: &BotFields,
        window: &Window,
        cx: &Context<BotsPage>,
    ) -> Stateful<Div> {
        let column = div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .w_full()
            .max_w(px(WIDTH))
            .mx_auto()
            .child(self.mode_setting(bot, fields, cx))
            .child(self.rules_setting(bot, fields, window, cx))
            .child(self.other_settings(bot, fields, window, cx))
            .child(self.what_it_reaches(bot, fields, cx));
        div()
            .id("bot-settings")
            .debug_selector(|| "bot-settings".to_string())
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p(px(24.))
            .child(column)
    }

    pub(super) fn why_it_isnt_saved(&self, bot: &BotId, setting: Setting, cx: &App) -> Option<Div> {
        let why = self.settings.trouble_with(bot, setting)?;
        Some(
            note(visible(why), cx.palette().error, cx)
                .debug_selector(|| "cant-save-it".to_string()),
        )
    }
}

pub(super) fn section(title: &'static str, cx: &App) -> Div {
    div().flex().flex_col().gap(px(8.)).child(name(title, cx))
}

pub(super) fn name(name: &'static str, cx: &App) -> Div {
    div()
        .text_role(TextRole::Label, cx)
        .text_color(hsla(cx.palette().text))
        .child(name)
}

pub(super) fn rows(each: impl IntoIterator<Item = Div>, cx: &App) -> Div {
    let palette = cx.palette();
    let border = hsla(palette.border);
    let each = each.into_iter().enumerate().map(move |(place, row)| {
        if place > 0 {
            row.border_t_1().border_color(border)
        } else {
            row
        }
    });
    div()
        .flex()
        .flex_col()
        .rounded(px(10.))
        .border_1()
        .border_color(border)
        .bg(hsla(palette.background))
        .children(each)
}

pub(in crate::bots_page) fn yellow_box(
    title: impl Into<SharedString>,
    text: &'static str,
    cx: &App,
) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .flex_col()
        .gap(px(3.))
        .px(px(13.))
        .py(px(9.))
        .rounded(px(8.))
        .border_1()
        .border_color(hsla(palette.soon_border.mix(palette.soon_box, 0.5)))
        .bg(hsla(palette.soon_box))
        .child(note(title, palette.soon, cx).text_role(TextRole::Button, cx))
        .child(note(text, palette.muted, cx))
}
