use gpui::{
    App, Context, Div, InteractiveElement, ParentElement, Stateful, StatefulInteractiveElement,
    Styled, div, px,
};
use tako_protocol::ask::{ErrorSource, ShownError};
use tako_protocol::bot::{Bot, BotRun};
use tako_protocol::storage::FileError;
use tako_terminal::visible;

use super::tabs::BotTab;
use super::{BotsPage, OpenSettingsAt, labels};
use crate::labels::{OPEN_FILE, TRY_AGAIN, in_your_time};
use crate::parts::error_line::{ASK_AN_AGENT, error_box, error_box_with_buttons_at_the_left};
use crate::pull_requests::draw::{main_button, note, other_button};
use crate::session_view::AskAnAgent;
use crate::settings_page::labels::place_and_reason;
use crate::settings_page::sections::Section;
use crate::theme::TakoTheme;
use crate::theme::type_scale::{TextRole, TextRoleExt};

impl BotsPage {
    pub(super) fn trouble_line(&self, bot: &Bot, cx: &Context<BotsPage>) -> Option<Div> {
        let trouble = self.trouble.as_ref().filter(|(of, _)| *of == bot.id);
        trouble.map(|(_, why)| {
            note(visible(why), cx.palette().error, cx)
                .debug_selector(|| "bot-trouble".to_string())
                .mt(px(10.))
        })
    }

    pub(super) fn missing_server_box(&self, bot: &Bot, cx: &Context<BotsPage>) -> Option<Div> {
        let server = bot.missing_server.as_ref()?;
        let text = title_and_why(
            labels::it_needs_the_server(&bot.id, server),
            labels::NOT_IN_YOUR_SERVERS.to_string(),
            cx,
        );
        let add = main_button("add-the-server", labels::add_the_server(server), cx)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(OpenSettingsAt(Section::McpServers))));
        let change = other_button("change-its-settings", labels::CHANGE_ITS_SETTINGS, cx)
            .on_click(cx.listener(|page, _, _, cx| page.show_tab(BotTab::Settings, cx)));
        let needs = error_box_with_buttons_at_the_left(text, vec![add, change], cx);
        Some(needs.debug_selector(|| "needs-a-server".to_string()))
    }

    pub(super) fn cant_read_box(&self, error: &FileError, cx: &Context<BotsPage>) -> Div {
        let source = ErrorSource::File {
            path: error.path.clone(),
        };
        let name = error.path.file_name().unwrap_or_default().to_string_lossy();
        let title = labels::cant_read(&visible(&name));
        let why = place_and_reason(error.line, &visible(&error.message));
        let now = self.now();
        let ask = AskAnAgent {
            source: source.clone(),
            shown: ShownError {
                message: title.clone(),
                output: why.clone(),
                at: in_your_time(&now.timestamp().to_string(), now.time_zone()),
            },
            folder: None,
        };
        let ask_error = self.ask_error.as_ref();
        let ask_error = ask_error.filter(|(about, _)| *about == source);
        let text =
            title_and_why(title, why, cx).children(ask_error.map(|(_, reason)| reason.clone()));
        let path = error.path.clone();
        let ask = other_button("ask-about-the-file", ASK_AN_AGENT, cx)
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(ask.clone())));
        let open = main_button("open-the-file", OPEN_FILE, cx)
            .on_click(move |_, _, cx| cx.open_with_system(&path));
        error_box_with_buttons_at_the_left(text, vec![ask, open], cx)
            .debug_selector(|| "cant-read-a-bot".to_string())
    }

    fn about_the_failed_run(&self, bot: &Bot, run: &BotRun, cx: &App) -> AskAnAgent {
        let connection = self.connection.read(cx);
        let live = connection.live_sessions().session(&run.run);
        let arm = live.and_then(|live| live.info().arms.first());
        let source = match arm {
            Some(arm) => ErrorSource::Arm {
                arm: arm.arm.clone(),
            },
            None => ErrorSource::File {
                path: bot.path.clone(),
            },
        };
        AskAnAgent {
            source,
            shown: ShownError {
                message: labels::failed(&bot.id),
                output: labels::why_it_ended(run),
                at: in_your_time(&run.started, self.now().time_zone()),
            },
            folder: None,
        }
    }

    pub(super) fn ask_about_the_run(
        &self,
        bot: &Bot,
        run: &BotRun,
        cx: &Context<BotsPage>,
    ) -> (Stateful<Div>, Option<String>) {
        let ask = self.about_the_failed_run(bot, run, cx);
        let error = self.ask_error.as_ref();
        let error = error.filter(|(about, _)| *about == ask.source);
        let error = error.map(|(_, reason)| reason.clone());
        let button = main_button("ask-about-the-run", ASK_AN_AGENT, cx)
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(ask.clone())));
        (button, error)
    }

    pub(super) fn failed_line(&self, bot: &Bot, run: &BotRun, cx: &Context<BotsPage>) -> Div {
        let (ask, error) = self.ask_about_the_run(bot, run, cx);
        let text = labels::failed_at(&bot.id, run, &self.now());
        let text = div().flex().flex_col().child(text).children(error);
        error_box(text, vec![ask], cx).debug_selector(|| "a-bot-failed".to_string())
    }

    pub(super) fn cant_list_box(&self, why: &str, cx: &Context<BotsPage>) -> Div {
        let text = title_and_why(labels::CANT_LIST.to_string(), why.to_string(), cx);
        let again = main_button("list-again", TRY_AGAIN, cx)
            .on_click(cx.listener(|page, _, _, cx| page.read(cx)));
        div().child(
            error_box_with_buttons_at_the_left(text, vec![again], cx)
                .debug_selector(|| "cant-list-bots".to_string()),
        )
    }
}

fn title_and_why(title: String, why: String, cx: &Context<BotsPage>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(3.))
        .child(div().text_role(TextRole::Button, cx).child(title))
        .child(why)
}
