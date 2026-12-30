use gpui::{Context, Task};
use tako_protocol::agent::{Agent, AgentFetching, AgentListResult, AgentUsedByResult};
use tako_protocol::agent_catalog::{AgentCatalog, AgentCatalogChanged, CatalogAgent, CatalogState};
use tako_protocol::types::Empty;
use tako_protocol::{CallError, Notification, method};

use super::{Connection, ConnectionEvent, read_params};

#[derive(Debug, Default)]
pub struct Catalog {
    pub last: Option<AgentCatalog>,
    pub is_reading: bool,
    pub error: Option<String>,
}

pub fn note_changed_agent(agents: &mut Vec<Agent>, event: &ConnectionEvent) {
    match event {
        ConnectionEvent::AgentChanged(changed) => replace(agents, changed),
        ConnectionEvent::AgentsListed(listed) => agents.clone_from(listed),
        _ => {}
    }
}

fn replace(agents: &mut [Agent], changed: &Agent) {
    if let Some(agent) = agents.iter_mut().find(|agent| agent.name == changed.name) {
        agent.clone_from(changed);
    }
}

impl Catalog {
    pub fn agents(&self) -> &[CatalogAgent] {
        self.last
            .as_ref()
            .map_or(&[], |catalog| catalog.agents.as_slice())
    }

    pub fn find(&self, name: &str) -> Option<&CatalogAgent> {
        self.agents().iter().find(|agent| agent.name == name)
    }

    fn change(&mut self, changed: CatalogAgent) {
        let agents = self.last.iter_mut().flat_map(|catalog| &mut catalog.agents);
        for agent in agents.filter(|agent| agent.name == changed.name) {
            agent.clone_from(&changed);
        }
    }

    fn change_state(&mut self, name: &str, state: CatalogState, reason: Option<String>) {
        if let Some(agent) = self.find(name).cloned() {
            self.change(CatalogAgent {
                state,
                reason,
                ..agent
            });
        }
    }
}

impl Connection {
    pub fn list_agents(
        &mut self,
        cx: &mut Context<Connection>,
    ) -> Task<Result<AgentListResult, CallError>> {
        let listing = self.call(cx, |takod| takod.list_agents());
        cx.spawn(async move |this, cx| {
            let listed = listing.await?;
            this.update(cx, |connection, cx| {
                connection.agents.clone_from(&listed.agents);
                cx.notify();
            })
            .ok();
            Ok(listed)
        })
    }

    pub fn fetch_of(&self, agent: &str) -> Option<&AgentFetching> {
        self.fetches.get(agent)
    }

    pub fn agents(&self) -> &[Agent] {
        &self.agents
    }

    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }

    pub fn read_the_catalog(&mut self, cx: &mut Context<Connection>) {
        if self.catalog.is_reading {
            return;
        }
        self.catalog.is_reading = true;
        let reading = self.call(cx, |takod| takod.agent_catalog());
        cx.spawn(async move |this, cx| {
            let read = reading.await;
            this.update(cx, |connection, cx| {
                connection.catalog.is_reading = false;
                match read {
                    Ok(catalog) => {
                        connection.catalog.last = Some(catalog);
                        connection.catalog.error = None;
                    }
                    Err(error) => connection.catalog.error = Some(error.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub fn install_agent(&mut self, agent: String, cx: &mut Context<Connection>) {
        self.catalog
            .change_state(&agent, CatalogState::Installing, None);
        let name = agent.clone();
        let asking = self.call(cx, move |takod| takod.fetch_agent(&name));
        cx.spawn(async move |this, cx| {
            if let Err(error) = asking.await {
                this.update(cx, |connection, cx| {
                    let why = Some(error.to_string());
                    connection
                        .catalog
                        .change_state(&agent, CatalogState::Failed, why);
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
        cx.notify();
    }

    pub fn stop_installing(&self, agent: String, cx: &mut Context<Connection>) {
        self.call(cx, move |takod| takod.stop_fetch(&agent))
            .detach();
    }

    pub fn arms_on_agent(
        &self,
        agent: String,
        cx: &mut Context<Connection>,
    ) -> Task<Result<AgentUsedByResult, CallError>> {
        self.call(cx, move |takod| takod.arms_on_agent(&agent))
    }

    pub fn remove_agent(
        &self,
        agent: String,
        cx: &mut Context<Connection>,
    ) -> Task<Result<Empty, CallError>> {
        self.call(cx, move |takod| takod.remove_agent(&agent))
    }

    pub(super) fn agents_changed(
        &mut self,
        notification: Notification,
        cx: &mut Context<Connection>,
    ) {
        match notification.method.as_str() {
            method::AGENT_CHANGED => {
                if let Some(agent) = read_params::<Agent>(notification.params) {
                    self.fetches.remove(&agent.name);
                    replace(&mut self.agents, &agent);
                    cx.emit(ConnectionEvent::AgentChanged(Box::new(agent)));
                }
            }
            method::AGENT_FETCHING => {
                if let Some(fetching) = read_params::<AgentFetching>(notification.params) {
                    self.fetches.insert(fetching.agent.clone(), fetching);
                }
            }
            method::AGENT_CATALOG_CHANGED => {
                let changed = read_params::<AgentCatalogChanged>(notification.params);
                for agent in changed.into_iter().flat_map(|changed| changed.agents) {
                    if agent.state != CatalogState::Installing {
                        self.fetches.remove(&agent.name);
                    }
                    self.catalog.change(agent);
                }
            }
            _ => self.list_agents_again(cx),
        }
        cx.notify();
    }

    fn list_agents_again(&mut self, cx: &mut Context<Connection>) {
        let listing = self.list_agents(cx);
        cx.spawn(async move |this, cx| {
            if let Ok(listed) = listing.await {
                this.update(cx, |_, cx| {
                    cx.emit(ConnectionEvent::AgentsListed(listed.agents));
                })
                .ok();
            }
        })
        .detach();
    }
}
