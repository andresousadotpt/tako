use gpui::prelude::FluentBuilder;
use gpui::{App, Context, Div, ParentElement, Styled, Window, div, px};
use gpui_component::input::Textarea;
use tako_protocol::bot::{Bot, BotId, BotRunState};

use crate::bots_page::{BotsPage, labels};
use crate::composer;
use crate::theme::{TakoTheme, hsla};

const WIDTH: f32 = 616.;

pub(in crate::bots_page) struct Says {
    pub placeholder: String,
    pub note: &'static str,
    pub can_send: bool,
}

pub(in crate::bots_page) fn says(bot: &Bot) -> Says {
    let name = labels::name(&bot.id);
    let (placeholder, note) = match bot.newest.as_ref().map(|run| run.state) {
        Some(BotRunState::Working) => (format!("Tell {name} something…"), labels::READS_IT_NEXT),
        Some(BotRunState::Stuck) => (format!("Answer {name}…"), labels::GOES_ON_WITH_IT),
        Some(BotRunState::Done) => (format!("Ask {name} for more…"), labels::GOES_ON_WHEN_DONE),
        Some(BotRunState::Failed | BotRunState::Stopped) => (
            format!("Ask {name} for more…"),
            labels::GOES_ON_FROM_ITS_RUN,
        ),
        None => (
            format!("Tell {name} what to do…"),
            labels::MESSAGE_STARTS_IT,
        ),
    };
    let is_over = !matches!(
        bot.newest.as_ref().map(|run| run.state),
        Some(BotRunState::Working | BotRunState::Stuck)
    );
    let can_send = bot.on || !is_over;
    Says {
        placeholder,
        note: if can_send {
            note
        } else {
            labels::TURN_IT_ON_FIRST
        },
        can_send,
    }
}

impl BotsPage {
    pub(in crate::bots_page) fn composer(
        &mut self,
        window: &mut Window,
        cx: &mut Context<BotsPage>,
    ) -> Option<Div> {
        let Says {
            placeholder,
            note,
            can_send,
        } = says(self.selected_bot()?);
        self.keep_each_bots_text(window, cx);
        if self.chat.placeholder != placeholder {
            self.chat.placeholder = placeholder.clone();
            self.chat.composer.update(cx, |composer, cx| {
                composer.set_placeholder(placeholder, window, cx)
            });
        }
        let is_empty = self.chat.composer.read(cx).value().trim().is_empty();
        let page = cx.entity().downgrade();
        let on_send = move |window: &mut Window, cx: &mut App| {
            page.update(cx, |page, cx| page.send_what_you_typed(window, cx))
                .ok();
        };
        let input = Textarea::new(&self.chat.composer)
            .appearance(false)
            .disabled(!can_send);
        let foot = div()
            .flex()
            .items_center()
            .gap_2()
            .child(composer::note(note.to_string(), cx))
            .child(composer::send_button(
                can_send && !is_empty && !self.chat.is_sending,
                on_send,
                cx,
            ));
        let body = composer::body()
            .child(composer::text_field(input, cx))
            .child(foot);
        let border = hsla(cx.palette().border_strong);
        let card = composer::card(border, cx).when(!can_send, |card| {
            card.bg(hsla(cx.palette().subtle)).shadow_none()
        });
        let trouble = self.trouble_line(self.selected_bot()?, cx);
        let composer = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .max_w(px(WIDTH))
            .mx_auto()
            .children(trouble)
            .child(card.child(body));
        Some(div().flex_none().px(px(24.)).pb_6().child(composer))
    }

    fn keep_each_bots_text(&mut self, window: &mut Window, cx: &mut Context<BotsPage>) {
        let now = self.selected.clone();
        if self.chat.typing_to == now {
            return;
        }
        let before = std::mem::replace(&mut self.chat.typing_to, now.clone());
        let text = self.chat.composer.read(cx).value().to_string();
        if let Some(before) = before {
            self.chat.unsent.insert(before, text);
        }
        let unsent = now.and_then(|bot| self.chat.unsent.remove(&bot));
        self.chat.composer.update(cx, |composer, cx| {
            composer.set_value(unsent.unwrap_or_default(), window, cx);
        });
    }

    pub(super) fn send_what_you_typed(&mut self, window: &mut Window, cx: &mut Context<BotsPage>) {
        let Some(bot) = self.selected_bot().filter(|bot| says(bot).can_send) else {
            return;
        };
        let bot = bot.id.clone();
        let text = self.chat.composer.read(cx).value().trim().to_string();
        if text.is_empty() || self.chat.is_sending {
            return;
        }
        self.chat.composer.update(cx, |composer, cx| {
            composer.set_value("", window, cx);
        });
        self.send(bot, text.clone(), Some(text), window, cx);
    }

    pub(super) fn send(
        &mut self,
        bot: BotId,
        text: String,
        typed: Option<String>,
        window: &mut Window,
        cx: &mut Context<BotsPage>,
    ) {
        if self.chat.is_sending {
            return;
        }
        self.chat.is_sending = true;
        self.trouble = None;
        let sending = self.connection.update(cx, |connection, cx| {
            connection.send_to_bot(bot.clone(), text, cx)
        });
        cx.spawn_in(window, async move |page, cx| {
            let sent = sending.await;
            page.update_in(cx, |page, window, cx| {
                page.chat.is_sending = false;
                if let Err(error) = sent {
                    page.give_back(&bot, typed, window, cx);
                    page.trouble = Some((bot, labels::cant_do("send it", &error)));
                }
                page.read(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn give_back(
        &mut self,
        bot: &BotId,
        typed: Option<String>,
        window: &mut Window,
        cx: &mut Context<BotsPage>,
    ) {
        let Some(typed) = typed else { return };
        if self.chat.typing_to.as_ref() != Some(bot) {
            self.chat.unsent.entry(bot.clone()).or_insert(typed);
            return;
        }
        if self.chat.composer.read(cx).value().is_empty() {
            self.chat.composer.update(cx, |composer, cx| {
                composer.set_value(typed, window, cx);
            });
        }
    }
}
