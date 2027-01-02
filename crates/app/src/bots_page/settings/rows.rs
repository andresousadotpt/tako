use std::env;

use gpui::{
    Anchor, App, Context, Div, InteractiveElement, IntoElement, ParentElement, Stateful,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use tako_protocol::bot::{Bot, BotFields, BotTrigger, BotWebhook};

use super::draw::{SIDE, name, rows};
use super::{Setting, labels};
use crate::bots_page::connect::Secret;
use crate::bots_page::{BotsPage, labels as page_labels};
use crate::labels::OPEN_FILE;
use crate::parts::dropdown::dropdown;
use crate::parts::menu::under_the_control;
use crate::pull_requests::draw::{note, other_button};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const DROPDOWN_WIDTH: f32 = 150.;

impl BotsPage {
    pub(super) fn other_settings(
        &self,
        bot: &Bot,
        fields: &BotFields,
        window: &Window,
        cx: &Context<BotsPage>,
    ) -> Div {
        let palette = cx.palette();
        let muted = |text: String| note(text, palette.muted, cx);
        let goal = self.goal_setting(bot, fields, window, cx);
        let works_in = self.works_in(bot, fields, cx);
        let starts = labels::what_starts_it_and_when(&fields.trigger, works_in.as_deref());
        let change = other_button("change-what-starts-it", labels::CHANGE, cx)
            .on_click(cx.listener(|page, _, window, cx| page.change_what_starts_it(window, cx)));
        let trigger = |control| row(page_labels::WHAT_STARTS_IT, muted(starts), control, cx);
        let trigger = match (&fields.trigger, &bot.webhook) {
            (BotTrigger::Webhook { .. }, Some(webhook)) => {
                trigger(None).child(self.github_line(bot, webhook, change, cx))
            }
            _ => trigger(Some(div().child(change))),
        };
        let loops = self.loop_choices(bot, fields, cx);
        let loop_name = loops.into_iter().find(|one| one.name == fields.loop_name);
        let loop_name = loop_name.map(|one| one.label).unwrap_or_default();
        let works_with = row(
            labels::LOOP,
            muted(labels::WHAT_A_LOOP_IS_FOR.to_string()),
            Some(self.setting_dropdown(
                Setting::Loop,
                "bot-loop",
                loop_name,
                BotsPage::open_the_loops,
                cx,
            )),
            cx,
        );
        let reports = row(
            labels::TELL_ME,
            muted(labels::ALWAYS_WHEN_STUCK.to_string()),
            Some(self.setting_dropdown(
                Setting::Reports,
                "bot-reports",
                labels::report(fields.reports).to_string(),
                BotsPage::open_the_reports,
                cx,
            )),
            cx,
        );
        let pick = other_button("pick-a-face", labels::PICK_A_FACE, cx)
            .on_click(cx.listener(|page, _, window, cx| page.open_the_faces(window, cx)));
        let face = row(
            labels::FACE,
            muted(labels::face(&fields.face).to_string()),
            Some(div().child(pick)),
            cx,
        );
        let path = bot.path.clone();
        let open = other_button("open-its-file", OPEN_FILE, cx)
            .on_click(move |_, _, cx| cx.open_with_system(&path));
        let place = page_labels::where_its_file_is(&bot.id, &bot.path, env::home_dir().as_deref());
        let file = row(
            labels::FILE,
            muted(place).text_role(TextRole::MonoSmall, cx),
            Some(div().child(open)),
            cx,
        );
        let trouble = |row: Div, setting| {
            row.children(
                self.why_it_isnt_saved(&bot.id, setting, cx)
                    .map(|why| why.mt(px(4.))),
            )
        };
        rows(
            [
                goal,
                trigger,
                trouble(works_with, Setting::Loop),
                trouble(reports, Setting::Reports),
                trouble(face, Setting::Face),
                file,
            ],
            cx,
        )
    }

    fn github_line(
        &self,
        bot: &Bot,
        webhook: &BotWebhook,
        change: Stateful<Div>,
        cx: &Context<BotsPage>,
    ) -> Div {
        let palette = cx.palette();
        let reached = match &webhook.reached {
            Some(at) => div()
                .flex()
                .gap(px(8.))
                .child(note("✓", palette.success, cx))
                .child(note(
                    page_labels::github_reached(at, &self.now()),
                    palette.text,
                    cx,
                )),
            None => note(page_labels::WAITS_FOR_GITHUB, palette.soon, cx),
        };
        let show = |id, label, secret: Secret| {
            let bot = bot.id.clone();
            other_button(id, label, cx).on_click(cx.listener(move |page, _, window, cx| {
                page.show_the_steps(bot.clone(), secret, window, cx)
            }))
        };
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .mt(px(6.))
            .child(reached)
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(show("another-secret", page_labels::NEW_SECRET, Secret::New))
                    .child(show("show-the-steps", labels::SHOW_THE_STEPS, Secret::Kept))
                    .child(change),
            )
    }

    fn setting_dropdown(
        &self,
        setting: Setting,
        id: &'static str,
        value: String,
        open: fn(&mut BotsPage, &mut Window, &mut Context<BotsPage>),
        cx: &Context<BotsPage>,
    ) -> Div {
        let value = div().min_w_0().truncate().child(value);
        let button: Stateful<Div> = dropdown(id, value, cx)
            .debug_selector(move || id.to_string())
            .justify_between()
            .w(px(DROPDOWN_WIDTH));
        let menu = self.settings.menu.as_ref();
        let menu = menu.filter(|menu| menu.setting == setting);
        let button = match menu {
            Some(_) => button,
            None => button.on_click(cx.listener(move |page, _, window, cx| open(page, window, cx))),
        };
        let menu = menu.map(|open| open.menu.clone());
        div()
            .relative()
            .child(button)
            .children(menu.map(|menu| under_the_control(menu, Anchor::TopRight)))
    }
}

pub(super) fn row(
    title: &'static str,
    says: impl IntoElement,
    control: Option<Div>,
    cx: &App,
) -> Div {
    let texts = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap(px(3.))
        .child(name(title, cx))
        .child(says);
    let line = div()
        .flex()
        .items_center()
        .gap(px(12.))
        .child(texts)
        .children(control.map(|control| control.flex_none()));
    div()
        .flex()
        .flex_col()
        .px(px(SIDE))
        .py(px(10.))
        .text_color(hsla(cx.palette().text))
        .child(line)
}
