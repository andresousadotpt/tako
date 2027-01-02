use gpui::{
    Anchor, AnyElement, Context, Div, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div,
};
use tako_protocol::bot::{Bot, BotContent};

use super::menu::WhichMenu;
use super::{BotsPage, labels};
use crate::parts::button::text_button;
use crate::parts::menu::{opens_a_menu, under_the_control};
use crate::parts::segments::{segment, segments};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BotTab {
    Chat,
    Runs,
}

impl BotTab {
    pub const ALL: [BotTab; 2] = [BotTab::Chat, BotTab::Runs];

    pub fn id(self) -> &'static str {
        match self {
            BotTab::Chat => "tab-chat",
            BotTab::Runs => "tab-runs",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            BotTab::Chat => labels::CHAT,
            BotTab::Runs => labels::RUNS,
        }
    }
}

impl BotsPage {
    pub(super) fn show_tab(&mut self, tab: BotTab, cx: &mut Context<BotsPage>) {
        self.tab = tab;
        self.menu = None;
        if tab == BotTab::Runs {
            self.read_the_runs(cx);
        }
        cx.notify();
    }

    pub(super) fn tabs(
        &self,
        bot: &Bot,
        narrow: bool,
        cx: &Context<BotsPage>,
    ) -> Option<AnyElement> {
        if matches!(bot.content, BotContent::Error(_)) {
            return None;
        }
        if narrow {
            return Some(self.tabs_menu(cx).into_any_element());
        }
        let each = BotTab::ALL.map(|tab| {
            segment(tab.id(), tab.label(), self.tab == tab, cx)
                .on_click(cx.listener(move |page, _, _, cx| page.show_tab(tab, cx)))
        });
        Some(segments(each, cx).into_any_element())
    }

    fn tabs_menu(&self, cx: &Context<BotsPage>) -> Div {
        let button = text_button(div().id("bot-tabs"), labels::PARTS_OF_A_BOT, cx)
            .debug_selector(|| "bot-tabs".to_string())
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(cx.palette().muted))
            .child(format!("{} ⌄", self.tab.label()));
        let open = cx.listener(|page, _, window, cx| page.open_menu(WhichMenu::Tabs, window, cx));
        let close = cx.listener(|page, _, window, cx| page.close_the_menu(window, cx));
        let menu = self.open_menu_of(WhichMenu::Tabs).map(|menu| {
            let rows = BotTab::ALL.map(|tab| {
                self.menu_row(tab.id(), tab.label(), cx.palette().text, cx)
                    .on_click(cx.listener(move |page, _, window, cx| {
                        page.close_the_menu(window, cx);
                        page.show_tab(tab, cx);
                    }))
            });
            self.menu_with(menu, rows, cx)
        });
        div()
            .relative()
            .flex_none()
            .child(opens_a_menu(button, menu.is_some(), open, close))
            .children(menu.map(|menu| under_the_control(menu, Anchor::TopRight)))
    }
}
