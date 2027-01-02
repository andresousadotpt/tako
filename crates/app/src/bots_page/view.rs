use std::env;

use gpui::prelude::FluentBuilder;
use gpui::{
    Anchor, Context, Div, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use tako_protocol::bot::{Bot, BotContent};
use tako_protocol::storage::FileError;

use super::list::face_of;
use super::tabs::BotTab;
use super::{BotsPage, InANarrowWindow, labels};
use crate::parts::face::face;
use crate::parts::menu::under_the_control;
use crate::pull_requests::draw::{blue_text, other_button};
use crate::session_view::is_narrow;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const LIST_WIDTH: f32 = 360.;
const HEADER: f32 = 56.;
const CHAT_WIDTH: f32 = 616.;
const FACE: f32 = 28.;

impl Render for BotsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<BotsPage>) -> impl IntoElement {
        let page = div()
            .id("bots-page")
            .debug_selector(|| "bots-page".to_string())
            .flex()
            .flex_1()
            .min_h_0()
            .w_full();
        if let Some(why) = &self.cant_list {
            let trouble = self.cant_list_box(why, cx);
            return page.p(px(32.)).child(trouble.w_full());
        }
        let narrow = is_narrow(window);
        let composer = self.composer(window, cx);
        let Some(list) = &self.list else {
            return page;
        };
        if list.bots.is_empty() && list.not_trusted.is_empty() {
            return page
                .child(self.no_bots_yet(cx))
                .children(self.form_dialog(window, cx));
        }
        if self.reviews_memory {
            return page.child(self.review_page(narrow, window, cx));
        }
        let dialog = self.form_dialog(window, cx);
        let dialog = dialog.or_else(|| self.steps_dialog(window, cx));
        let dialog = dialog.or_else(|| self.delete_question(window, cx));
        let dialog = dialog.or_else(|| self.new_start_dialog(window, cx));
        let shows_the_list = !narrow || self.narrow == InANarrowWindow::TheList;
        let shows_the_bot = !narrow || self.narrow == InANarrowWindow::TheBot;
        let bot = self.selected_bot().filter(|_| shows_the_bot);
        let column = div()
            .flex()
            .flex_col()
            .min_h_0()
            .map(|column| match narrow {
                true => column.flex_1().min_w_0(),
                false => column
                    .flex_none()
                    .w(px(LIST_WIDTH))
                    .border_r_1()
                    .border_color(hsla(cx.palette().border)),
            })
            .child(list_header(cx))
            .children(self.facts_line(cx))
            .child(self.list(list, cx));
        page.children(shows_the_list.then_some(column))
            .children(bot.map(|bot| self.bot(bot, narrow, composer, window, cx)))
            .children(dialog)
    }
}

fn list_header(cx: &Context<BotsPage>) -> Div {
    let new = other_button("new-bot", labels::PLUS_NEW_BOT, cx)
        .on_click(cx.listener(|page, _, window, cx| page.open_the_form(None, window, cx)));
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .h(px(HEADER))
        .px(px(20.))
        .child(
            div()
                .text_role(TextRole::SectionTitle, cx)
                .text_color(hsla(cx.palette().text))
                .child(labels::TITLE),
        )
        .child(new)
}

impl BotsPage {
    fn bot(
        &self,
        bot: &Bot,
        narrow: bool,
        composer: Option<Div>,
        window: &Window,
        cx: &Context<BotsPage>,
    ) -> Div {
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(self.bot_header(bot, narrow, cx))
            .map(|column| match &bot.content {
                BotContent::Fields(_) if self.changes.is_some() => {
                    let changes = self.changes.iter();
                    column.children(changes.map(|changes| self.what_it_changed(changes, cx)))
                }
                BotContent::Fields(fields) => match self.tab {
                    BotTab::Chat => column
                        .children(self.old_run_bar(cx))
                        .child(self.chat(cx))
                        .children(composer.filter(|_| self.chat.older.is_none())),
                    BotTab::Runs => column.child(self.runs(bot, cx)),
                    BotTab::Memory => column.child(self.memory_of(bot, window, cx)),
                    BotTab::Settings => column.child(self.settings_of(bot, fields, window, cx)),
                },
                BotContent::Error(error) => column.child(self.cant_read(error, cx)),
            })
    }

    fn bot_header(&self, bot: &Bot, narrow: bool, cx: &Context<BotsPage>) -> Div {
        let palette = cx.palette();
        let back = narrow.then(|| {
            blue_text("back-to-the-bots", labels::BACK, cx)
                .on_click(cx.listener(|page, _, _, cx| page.back_to_the_list(cx)))
        });
        let faces = self.faces_popover(bot, face_of(bot), cx);
        let path = labels::where_its_file_is(&bot.id, &bot.path, env::home_dir().as_deref());
        div()
            .debug_selector(|| "bot-header".to_string())
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.))
            .h(px(HEADER))
            .px(px(24.))
            .border_b_1()
            .border_color(hsla(palette.border))
            .children(back)
            .child(
                div()
                    .relative()
                    .flex_none()
                    .child(face(&bot.id, face_of(bot), FACE, cx))
                    .children(faces.map(|faces| under_the_control(faces, Anchor::TopLeft))),
            )
            .child(
                div()
                    .flex_none()
                    .text_role(TextRole::SectionTitle, cx)
                    .text_color(hsla(palette.text))
                    .child(labels::name(&bot.id)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_role(TextRole::MonoSmall, cx)
                    .text_color(hsla(palette.faint))
                    .when(!narrow, |place| place.child(path)),
            )
            .children(self.tabs(bot, narrow, cx))
            .child(self.more_button(bot, cx))
    }

    fn cant_read(&self, error: &FileError, cx: &Context<BotsPage>) -> Div {
        div().flex_1().min_h_0().p(px(24.)).child(
            self.cant_read_box(error, cx)
                .w_full()
                .max_w(px(CHAT_WIDTH))
                .mx_auto(),
        )
    }
}
