use gpui::{
    Context, Div, InteractiveElement, ParentElement, Stateful, StatefulInteractiveElement, Styled,
    div, px,
};

use super::{BotsPage, labels};
use crate::parts::button::{NamedButton, is_a_stop_for_tab};
use crate::pull_requests::draw::{buttons, main_button, note, other_button};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const WIDTH: f32 = 330.;

pub(super) struct Idea {
    id: &'static str,
    title: &'static str,
    says: &'static str,
    pub name: &'static str,
    pub goal: &'static str,
    pub cron: &'static str,
    pub works_in_a_repo: bool,
    pub hint: Option<&'static str>,
}

pub(super) const IDEAS: [Idea; 3] = [
    Idea {
        id: "idea-watch-my-prs",
        title: "Watch my PRs",
        says: "Tell me when a PR is stuck for a day.",
        name: "pr-watcher",
        goal: "Look at my open PRs. Tell me which ones had no change for a day, and who each one waits for.",
        cron: "0 9 * * *",
        works_in_a_repo: true,
        hint: None,
    },
    Idea {
        id: "idea-morning-inbox",
        title: "Morning inbox",
        says: "Each morning, sort my email and flag what needs me.",
        name: "morning-inbox",
        goal: "Sort my new email. Tell me which ones need an answer from me, and why.",
        cron: "0 8 * * *",
        works_in_a_repo: false,
        hint: Some(
            "It needs an MCP server for your email. Add one in Settings › MCP servers, then pick it in the bot's settings.",
        ),
    },
    Idea {
        id: "idea-dependency-bumps",
        title: "Dependency bumps",
        says: "Every Monday, bump patch versions and open a PR.",
        name: "dependency-bumps",
        goal: "Bump the patch versions of our dependencies. Run the tests, and open a PR.",
        cron: "0 9 * * 1",
        works_in_a_repo: true,
        hint: None,
    },
];

impl BotsPage {
    pub(super) fn no_bots_yet(&self, cx: &Context<BotsPage>) -> Div {
        let palette = cx.palette();
        let text = |text: &'static str, role: TextRole| {
            div()
                .text_role(role, cx)
                .text_color(hsla(palette.text))
                .child(text)
        };
        let new = main_button("new-bot", labels::PLUS_NEW_BOT, cx)
            .on_click(cx.listener(|page, _, window, cx| page.open_the_form(None, window, cx)));
        let write = other_button("write-a-goal", labels::WRITE_A_GOAL, cx)
            .on_click(cx.listener(|page, _, window, cx| page.open_the_form(None, window, cx)));
        div()
            .debug_selector(|| "no-bots-yet".to_string())
            .flex()
            .flex_col()
            .items_start()
            .gap(px(8.))
            .p(px(32.))
            .child(text(labels::TITLE, TextRole::Title))
            .child(note(labels::WHAT_BOTS_ARE, palette.muted, cx))
            .child(text(labels::NO_BOTS_YET, TextRole::Heading).pt(px(32.)))
            .child(note(labels::START_SMALL, palette.muted, cx).pb(px(4.)))
            .children(IDEAS.iter().map(|idea| self.idea_card(idea, cx)))
            .child(buttons().pt(px(6.)).child(new).child(write))
    }

    fn idea_card(&self, idea: &'static Idea, cx: &Context<BotsPage>) -> Stateful<Div> {
        let palette = cx.palette();
        let hover = hsla(palette.subtle);
        is_a_stop_for_tab(div().id(idea.id).button_named(idea.title))
            .debug_selector(|| idea.id.to_string())
            .flex()
            .flex_col()
            .gap(px(3.))
            .w(px(WIDTH))
            .px(px(15.))
            .py(px(12.))
            .rounded(px(8.))
            .border_1()
            .border_color(hsla(palette.border))
            .cursor_pointer()
            .hover(move |card| card.bg(hover))
            .child(
                div()
                    .text_role(TextRole::Label, cx)
                    .text_color(hsla(palette.text))
                    .child(idea.title),
            )
            .child(note(idea.says, palette.muted, cx))
            .on_click(
                cx.listener(move |page, _, window, cx| page.open_the_form(Some(idea), window, cx)),
            )
    }
}
