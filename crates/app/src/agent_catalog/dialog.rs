use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Context, Div, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    Render, StatefulInteractiveElement, Styled, Window, div, px, relative,
};
use gpui_component::input::Input;
use gpui_component::{Icon, Sizable};
use gpui_kit_assets::IconName;
use jiff::tz::TimeZone;
use tako_protocol::agent_catalog::{CatalogAgent, CatalogGroup};

use super::card::{Network, card};
use super::{AgentCatalogDialog, Open};
use crate::focus::stays_inside;
use crate::labels::agent_catalog as labels;
use crate::parts::button::{ButtonKind, button, text_button};
use crate::parts::dialog::{dialog_box, over_the_window};
use crate::parts::link::link;
use crate::parts::working::working;
use crate::tako_home;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const WIDTH: f32 = 860.;
const TALLEST: f32 = 0.94;
const BESIDE_THE_EDGE: f32 = 28.;
const BETWEEN_CARDS: f32 = 12.;
const MORE_AT_FIRST: usize = 4;

impl Render for AgentCatalogDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dialog = self
            .open
            .as_ref()
            .map(|open| over_the_window("agent-catalog-scrim", self.dialog(open, cx), cx));
        div().absolute().inset_0().children(dialog)
    }
}

impl AgentCatalogDialog {
    fn dialog(&self, open: &Open, cx: &Context<AgentCatalogDialog>) -> AnyElement {
        dialog_box("agent-catalog", WIDTH, cx)
            .track_focus(&open.focus)
            .map(|panel| stays_inside(panel, &open.focus))
            .on_key_down(cx.listener(|dialog, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    dialog.close(window, cx);
                }
            }))
            .flex_shrink_1()
            .min_h_0()
            .max_h(relative(TALLEST))
            .p_0()
            .gap_0()
            .child(self.head(cx))
            .child(
                div()
                    .id("agent-catalog-list")
                    .flex()
                    .flex_col()
                    .flex_initial()
                    .min_h_0()
                    .overflow_y_scroll()
                    .gap(px(24.))
                    .px(px(BESIDE_THE_EDGE))
                    .pt(px(18.))
                    .pb(px(16.))
                    .children(self.list(open, cx)),
            )
            .child(foot(cx))
            .into_any_element()
    }

    fn head(&self, cx: &Context<AgentCatalogDialog>) -> Div {
        let palette = cx.palette();
        let icon = Icon::new(IconName::X)
            .size(px(14.))
            .text_color(hsla(palette.muted));
        let close = div()
            .id("close-agent-catalog")
            .debug_selector(|| "close-agent-catalog".to_string())
            .flex_none()
            .p(px(3.))
            .child(icon);
        let close = text_button(close, labels::CLOSE, cx)
            .on_click(cx.listener(|dialog, _, window, cx| dialog.close(window, cx)));
        let title = div()
            .text_role(TextRole::SectionTitle, cx)
            .text_color(hsla(palette.text))
            .child(labels::TITLE);
        div()
            .flex()
            .flex_col()
            .flex_none()
            .px(px(BESIDE_THE_EDGE))
            .pt(px(24.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(title)
                    .child(close),
            )
            .child(
                div()
                    .mt(px(3.))
                    .text_role(TextRole::Detail, cx)
                    .text_color(hsla(palette.muted))
                    .child(labels::YOUR_OWN_ACCOUNT),
            )
            .child(self.search_field(cx).mt(px(15.)))
    }

    fn search_field(&self, cx: &App) -> Div {
        let icon = Icon::new(IconName::Search)
            .size(px(12.))
            .text_color(hsla(cx.palette().muted));
        let input = Input::new(&self.search)
            .small()
            .prefix(icon)
            .cleanable(true)
            .text_role(TextRole::Detail, cx);
        div()
            .debug_selector(|| "search-agents".to_string())
            .child(Styled::h(input, px(32.)))
    }

    fn list(&self, open: &Open, cx: &Context<AgentCatalogDialog>) -> Vec<AnyElement> {
        let catalog = self.connection.read(cx).catalog();
        let Some(last) = &catalog.last else {
            return vec![match &catalog.error {
                Some(error) => self.notice(error.clone(), cx).into_any_element(),
                None => div().child(working(cx)).into_any_element(),
            }];
        };
        let notice = match &catalog.error {
            Some(error) => Some(error.clone()),
            None => last
                .is_offline
                .then(|| labels::offline(last.read_at.as_deref(), &TimeZone::system())),
        };
        let network = if last.is_offline {
            Network::Offline
        } else {
            Network::Online
        };
        let query = self.search.read(cx).value().trim().to_string();
        let found: Vec<&CatalogAgent> = last
            .agents
            .iter()
            .filter(|agent| matches(agent, &query))
            .collect();
        let notice = notice.map(|notice| self.notice(notice, cx).into_any_element());
        if found.is_empty() && !query.is_empty() {
            let nothing = no_match(&query, cx).into_any_element();
            return notice.into_iter().chain([nothing]).collect();
        }
        let shows_all = open.shows_all || !query.is_empty();
        let groups = [CatalogGroup::Tested, CatalogGroup::More].map(|group| {
            let agents: Vec<&CatalogAgent> = found
                .iter()
                .copied()
                .filter(|agent| agent.group == group)
                .collect();
            let shown = match group {
                CatalogGroup::More if !shows_all => agents.len().min(MORE_AT_FIRST),
                _ => agents.len(),
            };
            (!agents.is_empty()).then(|| {
                self.group(group, &agents, shown, network, cx)
                    .into_any_element()
            })
        });
        notice
            .into_iter()
            .chain(groups.into_iter().flatten())
            .collect()
    }

    fn group(
        &self,
        group: CatalogGroup,
        agents: &[&CatalogAgent],
        shown: usize,
        network: Network,
        cx: &Context<AgentCatalogDialog>,
    ) -> Div {
        let palette = cx.palette();
        let (title, detail) = match group {
            CatalogGroup::Tested => (labels::TESTED, labels::WE_RAN_THEM),
            CatalogGroup::More => (labels::MORE, labels::NOT_TESTED),
        };
        let cards = agents[..shown]
            .chunks(2)
            .map(|pair| self.two_cards(pair, network, cx));
        let show_all = (shown < agents.len()).then(|| {
            link("show-all-agents", labels::show_all(agents.len()), cx)
                .self_start()
                .on_click(cx.listener(|dialog, _, _, cx| dialog.show_all(cx)))
        });
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(10.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .mb(px(2.))
                    .child(
                        div()
                            .text_role(TextRole::Button, cx)
                            .text_color(hsla(palette.text))
                            .child(title),
                    )
                    .child(
                        div()
                            .text_role(TextRole::Detail, cx)
                            .text_color(hsla(palette.muted))
                            .child(detail),
                    ),
            )
            .children(cards)
            .children(show_all.map(|show_all| div().flex().mt(px(6.)).child(show_all)))
    }

    fn two_cards(
        &self,
        pair: &[&CatalogAgent],
        network: Network,
        cx: &Context<AgentCatalogDialog>,
    ) -> Div {
        let column = || div().flex().flex_1().min_w_0();
        let cards = pair.iter().map(|agent| {
            let card = card(agent, network, &self.connection, cx);
            column().child(card.flex_1().min_w_0())
        });
        div()
            .flex()
            .gap(px(BETWEEN_CARDS))
            .children(cards)
            .when(pair.len() == 1, |row| row.child(column()))
    }

    fn notice(&self, text: String, cx: &Context<AgentCatalogDialog>) -> Div {
        let palette = cx.palette();
        let again = link("read-agents-again", labels::TRY_AGAIN, cx)
            .on_click(cx.listener(|dialog, _, _, cx| dialog.read_again(cx)));
        div()
            .debug_selector(|| "agents-offline".to_string())
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .gap_3()
            .min_h(px(34.))
            .px(px(12.))
            .py(px(7.))
            .rounded(px(8.))
            .border_1()
            .border_color(hsla(palette.border))
            .bg(hsla(palette.subtle))
            .child(
                div()
                    .min_w_0()
                    .text_role(TextRole::Detail, cx)
                    .text_color(hsla(palette.soon))
                    .child(text),
            )
            .child(again)
    }
}

fn matches(agent: &CatalogAgent, query: &str) -> bool {
    let query = query.to_lowercase();
    let texts = [
        Some(&agent.shown_name),
        Some(&agent.name),
        agent.maker.as_ref(),
    ];
    texts
        .into_iter()
        .flatten()
        .any(|text| text.to_lowercase().contains(&query))
}

fn no_match(query: &str, cx: &App) -> Div {
    let palette = cx.palette();
    let add = button(
        "add-your-own",
        labels::ADD_YOUR_OWN,
        ButtonKind::Secondary,
        cx,
    )
    .debug_selector(|| "add-your-own".to_string())
    .on_click(|_, _, cx| tako_home::show_your_agents(cx));
    div()
        .debug_selector(|| "no-agent-matches".to_string())
        .flex()
        .flex_col()
        .flex_none()
        .items_center()
        .gap(px(4.))
        .py(px(20.))
        .child(
            div()
                .text_role(TextRole::Label, cx)
                .text_color(hsla(palette.text))
                .child(labels::no_match(query)),
        )
        .child(
            div()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.muted))
                .child(labels::ACP_WORKS_TOO),
        )
        .child(div().mt(px(6.)).child(add))
}

fn foot(cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .gap_3()
        .px(px(BESIDE_THE_EDGE))
        .py(px(13.))
        .border_t_1()
        .border_color(hsla(palette.border))
        .child(
            div()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.muted))
                .child(labels::WHERE_IT_INSTALLS),
        )
        .child(
            link("add-with-a-file", labels::ADD_WITH_A_FILE, cx)
                .on_click(|_, _, cx| tako_home::show_your_agents(cx)),
        )
}
