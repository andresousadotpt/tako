use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Context, Div, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    Stateful, StatefulInteractiveElement, Styled, Window, div, px,
};
use tako_protocol::bot::BotWebhook;
use tako_terminal::visible;

use super::{Shown, events_of};
use crate::bots_page::new::{WIDTH, answers, title};
use crate::bots_page::trigger::events::names_on_github;
use crate::bots_page::{BotsPage, labels};
use crate::focus::stays_inside;
use crate::parts::dialog::dialog_box;
use crate::parts::field::FIELD_HEIGHT;
use crate::parts::question::from_anywhere;
use crate::parts::working::working;
use crate::pull_requests::draw::{main_button, note, other_button};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const SHOWN_AT_THE_END: usize = 4;
const DOTS: usize = 24;

impl BotsPage {
    pub(in crate::bots_page) fn steps_dialog(
        &self,
        window: &Window,
        cx: &Context<BotsPage>,
    ) -> Option<AnyElement> {
        let steps = self.steps.as_ref()?;
        let found = self.webhook_of(&steps.bot);
        let done = main_button("close-the-steps", labels::DONE, cx)
            .on_click(cx.listener(|page, _, window, cx| page.close_the_steps(window, cx)));
        let open = found.map(|(bot, _)| {
            let address = self.page_on_github(bot, cx);
            other_button("open-github", labels::OPEN_GITHUB, cx)
                .on_click(move |_, _, cx| cx.open_url(&address))
        });
        let dialog = stays_inside(dialog_box("webhook-steps", WIDTH, cx), &steps.focus)
            .track_focus(&steps.focus)
            .on_key_down(cx.listener(|page, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    page.close_the_steps(window, cx);
                }
            }))
            .child(title(
                labels::connect(&steps.bot),
                labels::SECRET_SHOWS_ONCE,
                cx,
            ))
            .map(|dialog| match found {
                None => dialog.child(note(labels::WAITS_FOR_THE_ADDRESS, cx.palette().muted, cx)),
                Some((bot, webhook)) => dialog
                    .child(self.step_with_the_address(webhook, cx))
                    .child(self.step_with_the_secret(&steps.secret, cx))
                    .child(step(
                        3,
                        labels::pick_the_events(&names_on_github(events_of(bot))),
                        cx,
                    ))
                    .child(self.github_reached(webhook, cx)),
            })
            .child(answers().children(open).child(done));
        Some(from_anywhere("webhook-steps-scrim", dialog, window, cx))
    }

    fn step_with_the_address(&self, webhook: &BotWebhook, cx: &Context<BotsPage>) -> Div {
        let address = webhook.url.clone();
        let copy = other_button("copy-the-address", labels::COPY, cx)
            .on_click(cx.listener(move |page, _, _, cx| page.copy(address.clone(), cx)));
        step(1, labels::POINT_YOUR_TUNNEL.to_string(), cx).child(under_a_step(value(
            visible(&webhook.url),
            copy,
            cx,
        )))
    }

    fn step_with_the_secret(&self, secret: &Shown, cx: &Context<BotsPage>) -> Div {
        let palette = cx.palette();
        let make_new = |label| {
            other_button("make-a-new-secret", label, cx)
                .on_click(cx.listener(|page, _, _, cx| page.make_a_new_secret(cx)))
        };
        let shown =
            match secret {
                Shown::WaitsForTheAddress | Shown::Saving => {
                    note(labels::SAVES_THE_SECRET, palette.muted, cx)
                }
                Shown::Kept => value("•".repeat(DOTS), make_new(labels::NEW_SECRET), cx)
                    .child(note(labels::CANT_SHOW_IT_AGAIN, palette.muted, cx)),
                Shown::Once(secret) => {
                    let text = secret.clone();
                    let copy = other_button("copy-the-secret", labels::COPY, cx)
                        .on_click(cx.listener(move |page, _, _, cx| page.copy(text.clone(), cx)));
                    value(only_the_end_of(secret), copy, cx)
                        .debug_selector(|| "new-secret".to_string())
                }
                Shown::CantSave(why) => div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(6.))
                    .child(
                        note(visible(why), palette.error, cx)
                            .debug_selector(|| "cant-save-the-secret".to_string()),
                    )
                    .child(make_new(crate::labels::TRY_AGAIN)),
            };
        step(2, labels::ADD_A_WEBHOOK.to_string(), cx)
            .child(under_a_step(note(
                labels::WHERE_ON_GITHUB,
                palette.muted,
                cx,
            )))
            .child(under_a_step(shown))
    }

    fn github_reached(&self, webhook: &BotWebhook, cx: &App) -> Div {
        let palette = cx.palette();
        if let Some(why) = &webhook.cant_listen {
            return note(visible(why), palette.error, cx)
                .debug_selector(|| "cant-listen".to_string());
        }
        let (mark, title, says) = match &webhook.reached {
            Some(at) => (
                note("✓", palette.success, cx).into_any_element(),
                labels::github_reached(at, &self.now()),
                None,
            ),
            None => (
                working(cx).into_any_element(),
                labels::WAITS_FOR_GITHUB.to_string(),
                Some(labels::COMES_WHEN_YOU_SAVE),
            ),
        };
        let id = match webhook.reached {
            Some(_) => "github-reached-tako",
            None => "waits-for-github",
        };
        div()
            .debug_selector(move || id.to_string())
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(12.))
            .py(px(8.))
            .rounded(px(8.))
            .border_1()
            .border_color(hsla(palette.border))
            .bg(hsla(palette.ice))
            .child(mark)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_role(TextRole::Button, cx)
                            .text_color(hsla(palette.text))
                            .child(title),
                    )
                    .children(says.map(|says| note(says, palette.muted, cx))),
            )
    }
}

fn step(number: usize, text: String, cx: &App) -> Div {
    let palette = cx.palette();
    let mark = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(20.))
        .rounded_full()
        .bg(hsla(palette.ice_strong))
        .text_role(TextRole::Button, cx)
        .text_color(hsla(palette.tako_blue_text))
        .child(number.to_string());
    let line = div().flex().items_center().gap(px(10.)).child(mark).child(
        div()
            .flex_1()
            .min_w_0()
            .text_role(TextRole::Body, cx)
            .text_color(hsla(palette.text))
            .child(text),
    );
    div().flex().flex_col().gap(px(6.)).child(line)
}

fn under_a_step(content: Div) -> Div {
    content.pl(px(30.))
}

fn value(text: String, button: Stateful<Div>, cx: &App) -> Div {
    let palette = cx.palette();
    let row = div()
        .flex()
        .items_center()
        .gap(px(12.))
        .child(
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .h(px(FIELD_HEIGHT))
                .px(px(10.))
                .rounded(px(6.))
                .border_1()
                .border_color(hsla(palette.border_strong))
                .text_role(TextRole::Mono, cx)
                .text_color(hsla(palette.text))
                .child(div().min_w_0().truncate().child(text)),
        )
        .child(button);
    div().flex().flex_col().gap(px(6.)).child(row)
}

fn only_the_end_of(secret: &str) -> String {
    let end = secret.len().saturating_sub(SHOWN_AT_THE_END);
    format!("{}{}", "•".repeat(DOTS), &secret[end..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_shows_only_its_end() {
        let shown = only_the_end_of("sample-secret-3f9a");
        assert!(shown.ends_with("•3f9a"));
        assert!(!shown.contains("secret"));
    }
}
