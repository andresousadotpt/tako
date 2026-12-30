use gpui::{
    AnyElement, Context, Div, Entity, EventEmitter, InteractiveElement, IntoElement, ParentElement,
    Render, Stateful, StatefulInteractiveElement, Styled, Subscription, Window, div, px,
};
use tako_protocol::agent::{Agent, AgentCopy, AgentSource, AgentState};

use crate::agent_catalog::card::{
    bar_at_the_bottom, button_for, cancel_button, install_button, name_and_detail,
};
use crate::connection::Connection;
use crate::labels::agent_catalog as labels;
use crate::labels::getting_an_agent::share_done;
use crate::link_state::LinkState;
use crate::parts::button::ButtonKind;
use crate::settings_page::parts::{block_heading, card};
use crate::theme::TakoTheme;

const ROW_HEIGHT: f32 = 64.;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignIn {
    pub agent: String,
}

enum Removing {
    Asking { arms: usize },
    Failed(String),
}

pub struct YourAgents {
    connection: Entity<Connection>,
    removing: Option<(String, Removing)>,
    listed_in: Option<u64>,
    _connection: Subscription,
}

impl EventEmitter<SignIn> for YourAgents {}

impl YourAgents {
    pub fn new(connection: Entity<Connection>, cx: &mut Context<YourAgents>) -> YourAgents {
        let watching = cx.observe(&connection, |agents, _, cx| {
            if agents.listed_in.is_some() {
                agents.open(cx);
            }
            cx.notify();
        });
        YourAgents {
            connection,
            removing: None,
            listed_in: None,
            _connection: watching,
        }
    }

    pub fn open(&mut self, cx: &mut Context<YourAgents>) {
        let connection = self.connection.read(cx);
        let generation = connection.generation();
        let is_listed = self.listed_in == Some(generation);
        if connection.state() != LinkState::Connected || is_listed {
            return;
        }
        self.listed_in = Some(generation);
        self.connection
            .update(cx, |connection, cx| connection.list_agents(cx))
            .detach();
    }

    pub fn close(&mut self) {
        self.listed_in = None;
        self.removing = None;
    }

    pub fn ask_to_remove(&mut self, agent: String, cx: &mut Context<YourAgents>) {
        let counting = self.connection.update(cx, |connection, cx| {
            connection.arms_on_agent(agent.clone(), cx)
        });
        cx.spawn(async move |agents, cx| {
            let removing = match counting.await {
                Ok(used) => Removing::Asking { arms: used.arms },
                Err(error) => Removing::Failed(error.to_string()),
            };
            agents
                .update(cx, |agents, cx| {
                    agents.removing = Some((agent, removing));
                    cx.notify();
                })
                .ok();
        })
        .detach();
    }

    fn keep(&mut self, cx: &mut Context<YourAgents>) {
        self.removing = None;
        cx.notify();
    }

    fn remove(&mut self, agent: String, cx: &mut Context<YourAgents>) {
        self.removing = None;
        let removing = self.connection.update(cx, |connection, cx| {
            connection.remove_agent(agent.clone(), cx)
        });
        cx.spawn(async move |agents, cx| {
            if let Err(error) = removing.await {
                agents
                    .update(cx, |agents, cx| {
                        agents.removing = Some((agent, Removing::Failed(error.to_string())));
                        cx.notify();
                    })
                    .ok();
            }
        })
        .detach();
        cx.notify();
    }

    fn row(&self, agent: &Agent, cx: &Context<YourAgents>) -> AnyElement {
        let removing = self
            .removing
            .as_ref()
            .filter(|(name, _)| *name == agent.name);
        match removing {
            Some((_, Removing::Asking { arms })) => self.question(agent, *arms, cx),
            Some((_, Removing::Failed(why))) => self.failed_removal(agent, why.clone(), cx),
            None if agent.state == AgentState::Fetching => self.installing(agent, cx),
            None => self.what_it_is(agent, cx),
        }
    }

    fn question(&self, agent: &Agent, arms: usize, cx: &Context<YourAgents>) -> AnyElement {
        let name = agent.name.clone();
        let keep = button_for(
            &agent.name,
            "keep",
            labels::KEEP_IT,
            ButtonKind::Secondary,
            cx,
        )
        .on_click(cx.listener(|agents, _, _, cx| agents.keep(cx)));
        let remove = button_for(
            &agent.name,
            "remove-now",
            labels::REMOVE,
            ButtonKind::Primary,
            cx,
        )
        .on_click(cx.listener(move |agents, _, _, cx| agents.remove(name.clone(), cx)));
        let texts = name_and_detail(
            &labels::remove_question(&agent.shown_name),
            labels::what_a_removal_does(arms),
            cx.palette().muted,
            cx,
        );
        line(agent)
            .child(texts)
            .child(buttons([keep, remove]))
            .into_any_element()
    }

    fn failed_removal(&self, agent: &Agent, why: String, cx: &Context<YourAgents>) -> AnyElement {
        let name = agent.name.clone();
        let again = button_for(
            &agent.name,
            "remove",
            labels::TRY_AGAIN,
            ButtonKind::Secondary,
            cx,
        )
        .on_click(cx.listener(move |agents, _, _, cx| agents.ask_to_remove(name.clone(), cx)));
        line(agent)
            .child(name_and_detail(
                &agent.shown_name,
                why,
                cx.palette().error,
                cx,
            ))
            .child(again)
            .into_any_element()
    }

    fn installing(&self, agent: &Agent, cx: &Context<YourAgents>) -> AnyElement {
        let fetching = self.connection.read(cx).fetch_of(&agent.name);
        let texts = name_and_detail(
            &agent.shown_name,
            labels::how_far(fetching),
            cx.palette().muted,
            cx,
        );
        line(agent)
            .child(texts)
            .child(cancel_button(&agent.name, &self.connection, cx))
            .child(bar_at_the_bottom(share_done(fetching), 6., cx))
            .into_any_element()
    }

    fn what_it_is(&self, agent: &Agent, cx: &Context<YourAgents>) -> AnyElement {
        let palette = cx.palette();
        let problem = self.problem_of(agent, cx);
        let color = if problem.is_some() {
            palette.error
        } else {
            palette.muted
        };
        let detail = problem.unwrap_or_else(|| labels::what_the_row_says(agent));
        line(agent)
            .child(name_and_detail(&agent.shown_name, detail, color, cx))
            .child(buttons(self.what_you_can_do(agent, cx)))
            .into_any_element()
    }

    fn has_a_terminal_to_sign_in(&self, cx: &Context<YourAgents>) -> bool {
        !self.connection.read(cx).sessions().is_empty()
    }

    fn problem_of(&self, agent: &Agent, cx: &Context<YourAgents>) -> Option<String> {
        if agent.is_signed_out {
            let label = if self.has_a_terminal_to_sign_in(cx) {
                labels::SIGNED_OUT
            } else {
                labels::SIGNED_OUT_WITH_NO_SESSION
            };
            return Some(label.to_string());
        }
        let is_wrong = matches!(
            agent.state,
            AgentState::Broken | AgentState::TooOld | AgentState::NeedsFetch
        );
        agent.reason.clone().filter(|_| is_wrong)
    }

    fn what_you_can_do(&self, agent: &Agent, cx: &Context<YourAgents>) -> Vec<Stateful<Div>> {
        let name = &agent.name;
        let mut buttons = Vec::new();
        if agent.is_signed_out && agent.can_sign_in && self.has_a_terminal_to_sign_in(cx) {
            let to = SignIn {
                agent: name.clone(),
            };
            buttons.push(
                button_for(name, "sign-in", labels::SIGN_IN, ButtonKind::Secondary, cx)
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(to.clone()))),
            );
        }
        if agent.copy == Some(AgentCopy::Takos) && has_a_copy(agent) {
            let removed = name.clone();
            buttons.push(
                button_for(name, "remove", labels::REMOVE, ButtonKind::Secondary, cx).on_click(
                    cx.listener(move |agents, _, _, cx| agents.ask_to_remove(removed.clone(), cx)),
                ),
            );
        }
        if agent.update.is_some() {
            buttons.push(install_button(name, labels::UPDATE, &self.connection, cx));
        }
        if a_fetch_can_fix(agent) {
            buttons.push(install_button(
                name,
                labels::TRY_AGAIN,
                &self.connection,
                cx,
            ));
        }
        if agent.state == AgentState::TooOld {
            let label = labels::get_takos_copy(agent.copy_bytes);
            buttons.push(install_button(name, label, &self.connection, cx));
        }
        buttons
    }
}

fn a_fetch_can_fix(agent: &Agent) -> bool {
    match agent.state {
        AgentState::NeedsFetch => agent.reason.is_some(),
        AgentState::Broken => agent.source != AgentSource::Yours,
        _ => false,
    }
}

fn has_a_copy(agent: &Agent) -> bool {
    agent.state == AgentState::Ready || agent.source == AgentSource::Installed
}

fn line(agent: &Agent) -> Div {
    let selector = format!("agent-{}", agent.name);
    div()
        .debug_selector(move || selector)
        .relative()
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .min_h(px(ROW_HEIGHT))
        .px(px(14.))
        .py(px(10.))
}

fn buttons(buttons: impl IntoIterator<Item = Stateful<Div>>) -> Div {
    div().flex().flex_none().gap_2().children(buttons)
}

pub fn is_on_this_mac(agent: &Agent) -> bool {
    agent.state != AgentState::NotInstalled
}

impl Render for YourAgents {
    fn render(&mut self, _: &mut Window, cx: &mut Context<YourAgents>) -> impl IntoElement {
        let agents = self.connection.read(cx).agents();
        let rows: Vec<AnyElement> = agents
            .iter()
            .filter(|agent| is_on_this_mac(agent))
            .map(|agent| self.row(agent, cx))
            .collect();
        let block = (!rows.is_empty()).then(|| {
            div()
                .debug_selector(|| "agents-on-this-mac".to_string())
                .flex()
                .flex_col()
                .gap_2()
                .child(block_heading(labels::FOUND_ON_THIS_MAC, None, cx))
                .child(card(rows, cx))
        });
        div().children(block)
    }
}
