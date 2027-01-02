mod draw;

use gpui::{ClipboardItem, Context, FocusHandle, Task, Window};
use tako_protocol::bot::setup::new_webhook_secret;
use tako_protocol::bot::{Bot, BotContent, BotId, BotTrigger, BotWebhook};

use super::labels::cant_do;
use super::{BotsPage, labels};
use crate::repo_place::repo_written_as;

const GITHUB: &str = "https://github.com";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Secret {
    New,
    Kept,
}

enum Shown {
    Kept,
    WaitsForTheAddress,
    Saving,
    Once(String),
    CantSave(String),
}

pub(super) struct Steps {
    bot: BotId,
    secret: Shown,
    saving: Task<()>,
    focus: FocusHandle,
    focus_before: Option<FocusHandle>,
}

impl BotsPage {
    pub(super) fn show_the_steps(
        &mut self,
        bot: BotId,
        secret: Secret,
        window: &mut Window,
        cx: &mut Context<BotsPage>,
    ) {
        let focus = cx.focus_handle();
        let focus_before = window.focused(cx);
        focus.focus(window, cx);
        self.menu = None;
        self.steps = Some(Steps {
            bot,
            secret: match secret {
                Secret::New => Shown::WaitsForTheAddress,
                Secret::Kept => Shown::Kept,
            },
            saving: Task::ready(()),
            focus,
            focus_before,
        });
        self.save_the_new_secret(cx);
        cx.notify();
    }

    pub(super) fn close_the_steps(&mut self, window: &mut Window, cx: &mut Context<BotsPage>) {
        if let Some(before) = self.steps.take().and_then(|steps| steps.focus_before) {
            before.focus(window, cx);
        }
        cx.notify();
    }

    fn webhook_of(&self, bot: &BotId) -> Option<(&Bot, &BotWebhook)> {
        let mut bots = self.list.iter().flat_map(|list| &list.bots);
        let bot = bots.find(|one| one.id == *bot)?;
        Some((bot, bot.webhook.as_ref()?))
    }

    fn make_a_new_secret(&mut self, cx: &mut Context<BotsPage>) {
        if let Some(steps) = &mut self.steps {
            steps.secret = Shown::WaitsForTheAddress;
        }
        self.save_the_new_secret(cx);
        cx.notify();
    }

    pub(super) fn save_the_new_secret(&mut self, cx: &mut Context<BotsPage>) {
        let Some(steps) = &self.steps else {
            return;
        };
        let webhook = self.webhook_of(&steps.bot).map(|(_, webhook)| webhook);
        let needs_one = match steps.secret {
            Shown::WaitsForTheAddress => true,
            Shown::Kept => webhook.is_some_and(|webhook| !webhook.has_secret),
            Shown::Saving | Shown::Once(_) | Shown::CantSave(_) => false,
        };
        let Some(webhook) = webhook.filter(|_| needs_one) else {
            return;
        };
        let name = webhook.secret.clone();
        let (shown, saving) = match new_webhook_secret() {
            Ok(secret) => (Shown::Saving, self.save_it(name, secret, cx)),
            Err(error) => {
                let why = labels::cant_make_a_secret(&error.to_string());
                (Shown::CantSave(why), Task::ready(()))
            }
        };
        if let Some(steps) = &mut self.steps {
            steps.secret = shown;
            steps.saving = saving;
        }
    }

    fn save_it(&self, name: String, secret: String, cx: &mut Context<BotsPage>) -> Task<()> {
        let saving = self.connection.update(cx, |connection, cx| {
            connection.set_secret(name, secret.clone(), cx)
        });
        cx.spawn(async move |page, cx| {
            let saved = saving.await;
            page.update(cx, |page, cx| {
                if let Some(steps) = &mut page.steps {
                    steps.secret = match saved {
                        Ok(_) => Shown::Once(secret),
                        Err(error) => Shown::CantSave(cant_do("save the secret", &error)),
                    };
                }
                cx.notify();
            })
            .ok();
        })
    }

    fn copy(&self, text: String, cx: &mut Context<BotsPage>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
    }

    fn page_on_github(&self, bot: &Bot, cx: &Context<BotsPage>) -> String {
        let BotContent::Fields(fields) = &bot.content else {
            return GITHUB.to_string();
        };
        let connection = self.connection.read(cx);
        let works_in = fields.repos.first();
        let works_in = works_in.and_then(|folder| repo_written_as(folder, connection));
        match bot.id.repo.clone().or(works_in) {
            Some(repo) if repo.0.starts_with("github.com/") => {
                format!("https://{}/settings/hooks/new", repo.0)
            }
            _ => GITHUB.to_string(),
        }
    }
}

fn events_of(bot: &Bot) -> &[String] {
    match &bot.content {
        BotContent::Fields(fields) => match &fields.trigger {
            BotTrigger::Webhook { events } => events,
            _ => &[],
        },
        BotContent::Error(_) => &[],
    }
}
