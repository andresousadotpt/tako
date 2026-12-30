use gpui::{
    AnyElement, App, Context, Div, Entity, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};
use tako_protocol::agent::{Agent, AgentCopy, AgentSource, AgentState};
use tako_protocol::agent_catalog::{CatalogAgent, CatalogState};

use super::NewSessionView;
use crate::agent_catalog::OpenTheCatalog;
use crate::agent_catalog::card::{cancel_button, install_button, name_and_detail};
use crate::connection::Connection;
use crate::getting_an_agent::too_old_card;
use crate::labels;
use crate::labels::agent_catalog as text;
use crate::labels::getting_an_agent::share_done;
use crate::parts::button::{ButtonKind, button};
use crate::parts::link::link;
use crate::parts::progress_bar::progress_bar;
use crate::parts::working::working;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const PICKS: usize = 3;
const PICK_HEIGHT: f32 = 60.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missing<'a> {
    EveryAgent,
    StillInstalling(&'a Agent),
    TooOld(&'a Agent),
}

impl Missing<'_> {
    pub fn of<'a>(agents: &'a [Agent], chosen: Option<&str>) -> Option<Missing<'a>> {
        let too_old = |agent: &&Agent| agent.state == AgentState::TooOld;
        let chosen = agents
            .iter()
            .find(|agent| Some(agent.name.as_str()) == chosen);
        if let Some(agent) = chosen.filter(too_old) {
            return Some(Missing::TooOld(agent));
        }
        if agents.is_empty() || agents.iter().any(is_usable) {
            return None;
        }
        let installing = agents
            .iter()
            .find(|agent| agent.state == AgentState::Fetching);
        let missing = installing
            .map(Missing::StillInstalling)
            .or_else(|| agents.iter().find(too_old).map(Missing::TooOld))
            .unwrap_or(Missing::EveryAgent);
        Some(missing)
    }
}

fn is_usable(agent: &Agent) -> bool {
    match agent.state {
        AgentState::Ready | AgentState::NeedsFetch => true,
        AgentState::Fetching => agent.copy == Some(AgentCopy::Yours),
        AgentState::NotInstalled | AgentState::TooOld | AgentState::Broken => false,
    }
}

pub fn chip(missing: &Missing, cx: &App) -> Option<Div> {
    let palette = cx.palette();
    let (text, color) = match missing {
        Missing::EveryAgent => (text::NO_AGENT_YET.to_string(), palette.muted),
        Missing::StillInstalling(agent) => (agent.shown_name.clone(), palette.label),
        Missing::TooOld(_) => return None,
    };
    let selector = match missing {
        Missing::EveryAgent => "no-agent-yet",
        _ => "installing-agent-chip",
    };
    let chip = div()
        .debug_selector(move || selector.to_string())
        .flex()
        .flex_none()
        .items_center()
        .h(px(23.))
        .px_2()
        .rounded(px(6.))
        .bg(hsla(palette.fill))
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(color))
        .child(text);
    Some(chip)
}

pub fn draw(
    missing: Missing,
    agents: &[Agent],
    connection: &Entity<Connection>,
    cx: &Context<NewSessionView>,
) -> AnyElement {
    match missing {
        Missing::EveryAgent => pick_one(agents, connection, cx).into_any_element(),
        Missing::StillInstalling(agent) => installing(agent, connection, cx).into_any_element(),
        Missing::TooOld(agent) => {
            let again = button("look-again", labels::TRY_AGAIN, ButtonKind::Primary, cx)
                .debug_selector(|| "look-again".to_string())
                .on_click(cx.listener(|view, _, _, cx| view.refresh_agents(cx)));
            too_old_card(agent, connection, again, cx).into_any_element()
        }
    }
}

fn pick_one(
    agents: &[Agent],
    connection: &Entity<Connection>,
    cx: &Context<NewSessionView>,
) -> Div {
    let palette = cx.palette();
    let catalog = connection.read(cx).catalog();
    let picks: Vec<&Agent> = agents
        .iter()
        .filter(|agent| agent.source == AgentSource::Shipped && agent.copy_bytes.is_some())
        .take(PICKS)
        .collect();
    let why_not = picks.iter().find_map(|agent| {
        let listed = catalog.find(&agent.name)?;
        failure_of(listed).map(str::to_string)
    });
    let see_all = link("see-all-agents", text::see_all(catalog.agents().len()), cx)
        .on_click(cx.listener(|_, _, _, cx| cx.emit(OpenTheCatalog)));
    let picks = picks.into_iter().map(|agent| {
        let has_failed = catalog
            .find(&agent.name)
            .is_some_and(|listed| failure_of(listed).is_some());
        pick(agent, has_failed, connection, cx)
    });
    card(cx)
        .debug_selector(|| "needs-an-agent".to_string())
        .child(title_and_text(
            text::NEEDS_AN_AGENT,
            text::YOUR_MESSAGE_STAYS,
            cx,
        ))
        .child(div().flex().gap_2().mt(px(9.)).children(picks))
        .children(why_not.map(|why| {
            div()
                .debug_selector(|| "install-failed".to_string())
                .mt(px(8.))
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.error))
                .child(why)
        }))
        .child(div().flex().mt(px(13.)).child(see_all))
}

fn failure_of(agent: &CatalogAgent) -> Option<&str> {
    agent
        .reason
        .as_deref()
        .filter(|_| agent.state == CatalogState::Failed)
}

fn pick(agent: &Agent, has_failed: bool, connection: &Entity<Connection>, cx: &App) -> Div {
    let palette = cx.palette();
    let size = agent.copy_bytes.map(text::megabytes).unwrap_or_default();
    let label = if has_failed {
        text::TRY_AGAIN
    } else {
        text::INSTALL
    };
    div()
        .flex()
        .flex_1()
        .min_w_0()
        .items_center()
        .gap_2()
        .min_h(px(PICK_HEIGHT))
        .pl(px(12.))
        .pr(px(10.))
        .rounded(px(8.))
        .border_1()
        .border_color(hsla(palette.border_strong))
        .bg(hsla(palette.background))
        .child(name_and_detail(&agent.shown_name, size, palette.muted, cx))
        .child(install_button(&agent.name, label, connection, cx))
}

fn installing(agent: &Agent, connection: &Entity<Connection>, cx: &App) -> Div {
    let palette = cx.palette();
    let fetching = connection.read(cx).fetch_of(&agent.name);
    let title = text::installing(&agent.shown_name);
    card(cx)
        .debug_selector(|| "installing-an-agent".to_string())
        .child(
            div()
                .flex()
                .gap_2()
                .child(div().flex_none().pt(px(3.)).child(working(cx)))
                .child(name_and_detail(
                    &title,
                    text::how_far(fetching),
                    palette.muted,
                    cx,
                ))
                .child(cancel_button(&agent.name, connection, cx)),
        )
        .child(
            div()
                .debug_selector(|| "install-progress".to_string())
                .mt(px(9.))
                .child(progress_bar(
                    share_done(fetching),
                    hsla(palette.border),
                    hsla(palette.tako_blue),
                )),
        )
}

fn card(cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .flex_col()
        .w_full()
        .mt(px(8.))
        .px(px(14.))
        .py(px(12.))
        .rounded(px(10.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.background))
}

fn title_and_text(title: &'static str, detail: &'static str, cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .flex_col()
        .gap(px(2.))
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
        )
}
