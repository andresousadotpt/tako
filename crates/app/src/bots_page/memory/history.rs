use gpui::prelude::FluentBuilder;
use gpui::{
    Anchor, Context, Div, FocusHandle, InteractiveElement, KeyDownEvent, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use tako_protocol::bot::{BotId, MemoryChange};
use tako_terminal::visible;

use super::waiting::Whose;
use super::{About, labels};
use crate::bots_page::BotsPage;
use crate::bots_page::labels::name;
use crate::focus::stays_inside;
use crate::parts::button::text_button;
use crate::parts::menu::{menu_box, opens_a_menu, under_the_control};
use crate::pull_requests::draw::{blue_text, note};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const WHEN: f32 = 84.;
const MENU: f32 = 210.;

pub(super) struct HistoryMenu {
    focus: FocusHandle,
    focus_before: Option<FocusHandle>,
}

impl BotsPage {
    pub(super) fn changes<'a>(
        &self,
        changes: impl Iterator<Item = &'a MemoryChange>,
        whose: Whose,
        cx: &Context<BotsPage>,
    ) -> Vec<Div> {
        let rows = changes.enumerate();
        rows.map(|(place, change)| {
            self.change_row(place, change, cx).map(|row| match whose {
                Whose::AllBots => row.pb(px(11.)),
                Whose::OneBot => row.py(px(11.)).when(place > 0, |row| {
                    row.border_t_1().border_color(hsla(cx.palette().border))
                }),
            })
        })
        .collect()
    }

    fn change_row(&self, place: usize, change: &MemoryChange, cx: &Context<BotsPage>) -> Div {
        let palette = cx.palette();
        let (bot, id) = (change.bot.clone(), change.change.clone());
        let about = About::Change(bot.clone(), id.clone());
        let undo = blue_text(("undo", place), labels::UNDO, cx)
            .debug_selector(move || format!("undo-{place}"))
            .on_click(cx.listener(move |page, _, _, cx| page.undo(bot.clone(), id.clone(), cx)));
        let trouble = self.memory.trouble_with(&about);
        div()
            .debug_selector(move || format!("change-{place}"))
            .flex()
            .flex_col()
            .gap(px(4.))
            .px(px(15.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .child(
                        note(
                            labels::when_it_changed(change, &self.now()),
                            palette.faint,
                            cx,
                        )
                        .flex_none()
                        .w(px(WHEN)),
                    )
                    .child(
                        note(labels::what_it_did(change), palette.text, cx)
                            .flex_1()
                            .min_w_0(),
                    )
                    .child(undo),
            )
            .children(trouble.map(|why| {
                note(visible(why), palette.error, cx)
                    .debug_selector(|| "memory-trouble".to_string())
            }))
    }

    fn open_the_history_menu(&mut self, window: &mut Window, cx: &mut Context<BotsPage>) {
        let focus = cx.focus_handle();
        let focus_before = window.focused(cx);
        focus.focus(window, cx);
        self.memory.menu = Some(HistoryMenu {
            focus,
            focus_before,
        });
        cx.notify();
    }

    fn close_the_history_menu(&mut self, window: &mut Window, cx: &mut Context<BotsPage>) {
        let menu = self.memory.menu.take();
        if let Some(before) = menu.and_then(|menu| menu.focus_before) {
            before.focus(window, cx);
        }
        cx.notify();
    }

    fn show_history_of(
        &mut self,
        only: Option<BotId>,
        window: &mut Window,
        cx: &mut Context<BotsPage>,
    ) {
        self.memory.only = only;
        self.close_the_history_menu(window, cx);
    }

    pub(super) fn whose_history(&self, cx: &Context<BotsPage>) -> Div {
        let button = text_button(div().id("whose-history"), labels::WHOSE_HISTORY, cx)
            .debug_selector(|| "whose-history".to_string())
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(cx.palette().muted))
            .child(format!("{} ⌄", labels::whose(self.memory.only.as_ref())));
        let open = cx.listener(|page, _, window, cx| page.open_the_history_menu(window, cx));
        let close = cx.listener(|page, _, window, cx| page.close_the_history_menu(window, cx));
        let menu = self.memory.menu.as_ref().map(|menu| {
            let mut bots: Vec<&BotId> = Vec::new();
            for change in &self.memory.of_all.changes {
                if !bots.contains(&&change.bot) {
                    bots.push(&change.bot);
                }
            }
            let hover = hsla(cx.palette().fill);
            let choices = std::iter::once(None).chain(bots.into_iter().map(Some));
            let rows = choices.enumerate().map(|(place, only)| {
                let label = only.map_or(labels::ALL_BOTS.to_string(), name);
                let only = only.cloned();
                text_button(div().id(("history-of", place)), label.clone(), cx)
                    .debug_selector(move || format!("history-of-{place}"))
                    .px_2()
                    .py(px(7.))
                    .rounded(px(6.))
                    .text_role(TextRole::Body, cx)
                    .text_color(hsla(cx.palette().text))
                    .hover(move |style| style.bg(hover))
                    .focus_visible(move |style| style.bg(hover))
                    .child(label)
                    .on_click(cx.listener(move |page, _, window, cx| {
                        page.show_history_of(only.clone(), window, cx)
                    }))
            });
            stays_inside(menu_box("history-menu", MENU, cx), &menu.focus)
                .track_focus(&menu.focus)
                .on_key_down(cx.listener(|page, event: &KeyDownEvent, window, cx| {
                    match event.keystroke.key.as_str() {
                        "escape" => page.close_the_history_menu(window, cx),
                        "down" => window.focus_next(cx),
                        "up" => window.focus_prev(cx),
                        _ => return,
                    }
                    cx.stop_propagation();
                }))
                .on_mouse_down_out(
                    cx.listener(|page, _, window, cx| page.close_the_history_menu(window, cx)),
                )
                .children(rows)
        });
        div()
            .relative()
            .flex_none()
            .child(opens_a_menu(button, menu.is_some(), open, close))
            .children(menu.map(|menu| under_the_control(menu, Anchor::TopRight)))
    }
}
