use std::rc::Rc;

use gpui::{
    Anchor, AnyElement, App, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    Pixels, RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::button::Button;
use gpui_component::popover::Popover;
use gpui_component::{ActiveTheme, Disableable, Selectable};
use tako_protocol::agent::{Agent, model_name};
use tako_protocol::model::ModelSetting;
use tako_protocol::session::SessionArm;

use crate::composer;
use crate::labels;
use crate::parts::dropdown::{CHEVRON, dropdown_button};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const TALLEST_LIST: Pixels = px(254.);
pub const BUTTON_ID: &str = "model-button";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub id: String,
    pub label: String,
    pub grayed_out: Option<String>,
    pub picked: bool,
    pub setting: ModelSetting,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choices {
    pub agents: Vec<Choice>,
    pub models: Vec<Choice>,
    pub efforts: Vec<Choice>,
}

pub struct Picker {
    pub choices: Choices,
    pub label: String,
    pub can_clear: bool,
    pub busy: bool,
    pub is_off: bool,
}

impl Picker {
    pub fn of(
        picked: Option<&ModelSetting>,
        your_model: Option<&ModelSetting>,
        agent: Option<&str>,
        agents: &[Agent],
        arms: &[SessionArm],
    ) -> Picker {
        let shown = picked.or(your_model);
        Picker {
            choices: choices(shown, agent, agents, arms),
            label: labels::model_button(shown, picked.is_none() && shown.is_some(), agent, agents),
            can_clear: picked.is_some(),
            busy: false,
            is_off: false,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Texts {
    note: &'static str,
    clear: &'static str,
}

pub struct InAFile {
    pub id: &'static str,
    pub note: &'static str,
    pub clear: &'static str,
    pub width: Option<f32>,
}

pub type OnPick = Rc<dyn Fn(Option<ModelSetting>, &mut App)>;

pub struct ModelPicks {
    on_open: Box<dyn Fn(&mut App)>,
    on_pick: OnPick,
}

impl ModelPicks {
    pub fn new<V: 'static>(
        view: Entity<V>,
        refresh: fn(&mut V, &mut Context<V>),
        pick: fn(&mut V, Option<ModelSetting>, &mut Context<V>),
    ) -> ModelPicks {
        let opening = view.downgrade();
        let picking = view.downgrade();
        ModelPicks {
            on_open: Box::new(move |cx| {
                opening.update(cx, refresh).ok();
            }),
            on_pick: Rc::new(move |model, cx| {
                picking.update(cx, |view, cx| pick(view, model, cx)).ok();
            }),
        }
    }
}

pub fn note_id(choice_id: &str) -> String {
    format!("{choice_id}-note")
}

pub fn choices(
    shown: Option<&ModelSetting>,
    agent: Option<&str>,
    agents: &[Agent],
    arms: &[SessionArm],
) -> Choices {
    let Some(agent) = agent else {
        return Choices {
            agents: agent_choices(None, agents),
            ..Choices::default()
        };
    };
    let name = shown.and_then(|shown| shown.name.as_deref());
    let effort = shown.and_then(|shown| shown.effort.as_deref());
    Choices {
        agents: agent_choices(Some(agent), agents),
        models: model_choices(agent, name, agents),
        efforts: effort_choices(agent, name, effort, agents, arms),
    }
}

fn agent_choices(picked: Option<&str>, agents: &[Agent]) -> Vec<Choice> {
    agents
        .iter()
        .map(|agent| Choice {
            id: format!("model-agent-{}", agent.name),
            label: agent.shown_name.clone(),
            grayed_out: (!agent.state.can_start_an_arm()).then(|| {
                agent
                    .reason
                    .clone()
                    .unwrap_or_else(|| labels::agent_not_ready(&agent.shown_name))
            }),
            picked: picked == Some(agent.name.as_str()),
            setting: setting(agent.name.as_str(), None, None),
        })
        .collect()
}

fn model_choices(agent: &str, picked: Option<&str>, agents: &[Agent]) -> Vec<Choice> {
    let listed = agents.iter().find(|listed| listed.name == agent);
    let offered = listed
        .map(|listed| listed.models.as_slice())
        .unwrap_or_default()
        .iter()
        .map(|model| (model.clone(), None));
    let grayed_out = listed
        .map(|listed| listed.grayed_out_models.as_slice())
        .unwrap_or_default()
        .iter()
        .map(|grayed| (grayed.model.clone(), Some(grayed.reason.clone())));
    let mut models: Vec<(String, Option<String>)> = offered.chain(grayed_out).collect();
    if let Some(picked) = picked.filter(|picked| models.iter().all(|(model, _)| model != picked)) {
        models.push((picked.to_string(), None));
    }
    let default = Choice {
        id: "model-name-default".to_string(),
        label: labels::AGENTS_DEFAULT.to_string(),
        grayed_out: None,
        picked: picked.is_none(),
        setting: setting(agent, None, None),
    };
    let named = models.into_iter().map(|(model, grayed_out)| Choice {
        id: format!("model-name-{model}"),
        picked: picked == Some(model.as_str()),
        setting: setting(agent, Some(&model), None),
        label: model_name(agents, agent, &model).to_string(),
        grayed_out,
    });
    std::iter::once(default).chain(named).collect()
}

fn effort_choices(
    agent: &str,
    name: Option<&str>,
    picked: Option<&str>,
    agents: &[Agent],
    arms: &[SessionArm],
) -> Vec<Choice> {
    let mut efforts: Vec<String> = Vec::new();
    let offered = name
        .and_then(|name| offered_efforts(agent, name, agents))
        .unwrap_or_default();
    let seen = arms
        .iter()
        .filter(|arm| arm.agent == agent)
        .filter_map(|arm| arm.model.as_ref())
        .filter(|model| name.is_none() || model.model.as_deref() == name)
        .filter_map(|model| model.effort.clone());
    for effort in offered
        .into_iter()
        .chain(seen)
        .chain(picked.map(str::to_string))
    {
        if !efforts.contains(&effort) {
            efforts.push(effort);
        }
    }
    let default = Choice {
        id: "model-effort-default".to_string(),
        label: labels::AGENTS_DEFAULT.to_string(),
        grayed_out: None,
        picked: picked.is_none(),
        setting: setting(agent, name, None),
    };
    let named = efforts.into_iter().map(|effort| Choice {
        id: format!("model-effort-{effort}"),
        picked: picked == Some(effort.as_str()),
        setting: setting(agent, name, Some(&effort)),
        label: effort,
        grayed_out: None,
    });
    std::iter::once(default).chain(named).collect()
}

fn offered_efforts(agent: &str, name: &str, agents: &[Agent]) -> Option<Vec<String>> {
    agents
        .iter()
        .find(|listed| listed.name == agent)?
        .efforts
        .iter()
        .find(|listed| listed.model == name)
        .map(|listed| listed.efforts.clone())
}

fn setting(agent: &str, name: Option<&str>, effort: Option<&str>) -> ModelSetting {
    ModelSetting {
        agent: Some(agent.to_string()),
        name: name.map(str::to_string),
        effort: effort.map(str::to_string),
    }
}

pub fn render(picker: Picker, anchor: Anchor, picks: ModelPicks, cx: &App) -> impl IntoElement {
    let label = format!("{} {CHEVRON}", picker.label);
    let button = composer::chip(BUTTON_ID, BUTTON_ID, cx).label(label);
    let texts = Texts {
        note: labels::NEW_ARMS_USE_THIS_MODEL,
        clear: labels::CLEAR_SESSION_MODEL,
    };
    opened_by(button, picker, texts, anchor, picks, cx)
}

pub fn render_in_a_file(picker: Picker, look: InAFile, picks: ModelPicks, cx: &App) -> AnyElement {
    let label = picker.label.clone();
    let button = dropdown_button(look.id, label, look.width, cx);
    let texts = Texts {
        note: look.note,
        clear: look.clear,
    };
    opened_by(button, picker, texts, Anchor::TopRight, picks, cx)
}

pub fn render_in_a_row(id: String, picker: Picker, pick: OnPick) -> AnyElement {
    let texts = Texts {
        note: labels::task::FOR_THIS_TASK_ONLY,
        clear: labels::CLEAR_SESSION_MODEL,
    };
    let trigger = RowTrigger {
        id: id.clone().into(),
        label: format!("{} {CHEVRON}", picker.label).into(),
        is_open: false,
    };
    let picker = Rc::new(picker);
    Popover::new(SharedString::from(format!("{id}-menu")))
        .anchor(Anchor::TopRight)
        .trigger(trigger)
        .content(move |_, _, cx| panel(&picker, texts, &pick, cx))
        .into_any_element()
}

#[derive(IntoElement)]
struct RowTrigger {
    id: SharedString,
    label: SharedString,
    is_open: bool,
}

impl Selectable for RowTrigger {
    fn selected(mut self, selected: bool) -> Self {
        self.is_open = selected;
        self
    }

    fn is_selected(&self) -> bool {
        self.is_open
    }
}

impl RenderOnce for RowTrigger {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = cx.palette();
        let selector = self.id.to_string();
        let hover = hsla(palette.fill);
        let trigger = div()
            .id(self.id)
            .debug_selector(move || selector)
            .min_w_0()
            .px_2()
            .py(px(3.))
            .mr(px(-8.))
            .my(px(-4.))
            .rounded(px(6.))
            .border_1()
            .cursor_pointer()
            .truncate()
            .text_role(TextRole::Detail, cx)
            .child(self.label);
        if self.is_open {
            trigger
                .border_color(hsla(palette.active))
                .bg(hsla(palette.background))
                .text_color(hsla(palette.text))
        } else {
            trigger
                .border_color(gpui::transparent_black())
                .text_color(hsla(palette.muted))
                .hover(move |style| style.bg(hover))
        }
    }
}

fn opened_by(
    button: Button,
    picker: Picker,
    texts: Texts,
    anchor: Anchor,
    picks: ModelPicks,
    cx: &App,
) -> AnyElement {
    let ModelPicks { on_open, on_pick } = picks;
    if picker.is_off {
        let color = hsla(cx.palette().faint);
        return button.disabled(true).text_color(color).into_any_element();
    }
    let picker = Rc::new(picker);
    Popover::new("model-picker")
        .anchor(anchor)
        .trigger(button)
        .on_open_change(move |open, _, cx| {
            if *open {
                on_open(cx);
            }
        })
        .content(move |_, _, cx| panel(&picker, texts, &on_pick, cx))
        .into_any_element()
}

fn panel(picker: &Picker, texts: Texts, on_pick: &OnPick, cx: &App) -> AnyElement {
    let choices = &picker.choices;
    div()
        .debug_selector(|| "model-picker".to_string())
        .flex()
        .flex_col()
        .gap_1()
        .w(px(300.))
        .text_role(TextRole::Body, cx)
        .child(section(
            labels::AGENT_HEADING,
            &choices.agents,
            picker,
            on_pick,
            cx,
        ))
        .children(
            (!choices.models.is_empty())
                .then(|| section(labels::MODEL_HEADING, &choices.models, picker, on_pick, cx)),
        )
        .children((!choices.efforts.is_empty()).then(|| {
            section(
                labels::EFFORT_HEADING,
                &choices.efforts,
                picker,
                on_pick,
                cx,
            )
        }))
        .child(
            div()
                .debug_selector(|| "model-picker-note".to_string())
                .pt_2()
                .text_role(TextRole::Detail, cx)
                .text_color(cx.theme().muted_foreground)
                .child(texts.note),
        )
        .children(
            picker
                .can_clear
                .then(|| clear_row(picker, texts.clear, on_pick, cx)),
        )
        .into_any_element()
}

fn section(
    heading: &'static str,
    choices: &[Choice],
    picker: &Picker,
    on_pick: &OnPick,
    cx: &App,
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .pt_1()
        .child(
            div()
                .px_2()
                .text_role(TextRole::Detail, cx)
                .text_color(cx.theme().muted_foreground)
                .child(heading),
        )
        .child(
            div()
                .id(heading)
                .flex()
                .flex_col()
                .max_h(TALLEST_LIST)
                .overflow_y_scroll()
                .children(
                    choices
                        .iter()
                        .map(|choice| choice_row(choice, picker.busy, on_pick, cx)),
                ),
        )
}

fn choice_row(choice: &Choice, busy: bool, on_pick: &OnPick, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let id = choice.id.clone();
    let note = note_id(&choice.id);
    let mark = if choice.picked { "✓" } else { "" };
    let row = div()
        .id(SharedString::from(id.clone()))
        .debug_selector(move || id)
        .flex()
        .items_center()
        .gap_2()
        .min_w_0()
        .px_2()
        .py_1()
        .rounded(px(4.))
        .child(div().w(px(12.)).flex_none().child(mark))
        .child(div().flex_none().child(choice.label.clone()))
        .children(choice.grayed_out.clone().map(|reason| {
            div()
                .debug_selector(move || note)
                .min_w_0()
                .truncate()
                .text_role(TextRole::Detail, cx)
                .child(reason)
        }));
    if choice.grayed_out.is_some() {
        return row.text_color(theme.muted_foreground);
    }
    if busy {
        return row;
    }
    let hover = theme.secondary_hover;
    let setting = choice.setting.clone();
    let on_pick = Rc::clone(on_pick);
    row.cursor_pointer()
        .hover(move |style| style.bg(hover))
        .on_click(move |_, _, cx| on_pick(Some(setting.clone()), cx))
}

fn clear_row(picker: &Picker, text: &'static str, on_pick: &OnPick, cx: &App) -> impl IntoElement {
    let row = div()
        .id("model-clear")
        .debug_selector(|| "model-clear".to_string())
        .mt_1()
        .px_2()
        .py_1()
        .rounded(px(4.))
        .border_t_1()
        .border_color(cx.theme().border)
        .child(text);
    if picker.busy {
        return row;
    }
    let hover = cx.theme().secondary_hover;
    let on_pick = Rc::clone(on_pick);
    row.cursor_pointer()
        .hover(move |style| style.bg(hover))
        .on_click(move |_, _, cx| on_pick(None, cx))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    use tako_protocol::agent::{AgentSource, AgentState};
    use tako_protocol::arm::ArmId;
    use tako_protocol::model::{ArmModel, GrayedOutModel, ModelEfforts, ModelSource};
    use tako_protocol::session::ArmState;
    use tako_protocol::storage::RepoId;
    use tako_protocol::trust::ArmConfig;

    use super::*;

    fn shown(name: &str) -> &str {
        match name {
            "claude-code" => "Claude Code",
            other => other,
        }
    }

    fn agent(name: &str, state: AgentState) -> Agent {
        Agent {
            name: name.to_string(),
            shown_name: shown(name).to_string(),
            source: AgentSource::Shipped,
            state,
            reason: None,
            version: None,
            modes: Vec::new(),
            models: vec!["opus".to_string(), "sonnet".to_string()],
            model_names: BTreeMap::from([
                ("opus".to_string(), "Opus 5.5".to_string()),
                ("haiku".to_string(), "Haiku 4.5".to_string()),
            ]),
            grayed_out_models: vec![GrayedOutModel {
                model: "haiku".to_string(),
                reason: format!("{} doesn't list haiku.", shown(name)),
            }],
            efforts: vec![
                ModelEfforts {
                    model: "sonnet".to_string(),
                    efforts: vec!["low".to_string(), "medium".to_string()],
                },
                ModelEfforts {
                    model: "opus".to_string(),
                    efforts: vec!["max".to_string()],
                },
            ],
            attach: None,
            hides_tools: Vec::new(),
            has_sandbox: false,
            details: None,
            copy: None,
            update: None,
            is_signed_out: false,
            can_sign_in: false,
            copy_bytes: None,
        }
    }

    fn arm_on(name: &str, model: &str, effort: &str) -> SessionArm {
        SessionArm {
            arm: ArmId(name.to_string()),
            agent: "claude-code".to_string(),
            repo: RepoId("github.com/acme/api".to_string()),
            worktree: Some(PathBuf::from("/Users/example/.tako/worktrees/api").join(name)),
            branch: Some(format!("tako/api/{name}")),
            your_folder: None,
            state: ArmState::Running,
            mode: None,
            model: Some(ArmModel {
                arm: ArmId(name.to_string()),
                agent: "claude-code".to_string(),
                model: Some(model.to_string()),
                effort: Some(effort.to_string()),
                from: Some(ModelSource::Session),
                reason: None,
                grayed_out: Vec::new(),
            }),
            paused: None,
            in_turn: false,
            waits_for: None,
            waits_for_fetch: false,
            failure: None,
            goes_on: false,
            has_agent_session: true,
            prompt_waits: false,
            config: ArmConfig::On,
            usage: None,
        }
    }

    fn sonnet(effort: Option<&str>) -> ModelSetting {
        setting("claude-code", Some("sonnet"), effort)
    }

    fn labels_of(choices: &[Choice]) -> Vec<&str> {
        choices.iter().map(|choice| choice.label.as_str()).collect()
    }

    fn picked(choices: &[Choice]) -> Vec<&str> {
        choices
            .iter()
            .filter(|choice| choice.picked)
            .map(|choice| choice.label.as_str())
            .collect()
    }

    #[test]
    fn an_agent_tako_still_has_to_get_can_be_picked() {
        let agents = [
            agent("claude-code", AgentState::NeedsFetch),
            agent("codex", AgentState::TooOld),
        ];
        let choices = choices(None, None, &agents, &[]);
        assert!(choices.agents[0].grayed_out.is_none());
        assert!(choices.agents[1].grayed_out.is_some());
    }

    #[test]
    fn an_agent_that_isnt_ready_is_grayed_out_with_its_reason() {
        let mut codex = agent("codex", AgentState::NotInstalled);
        codex.reason = Some("codex needs Node.".to_string());
        let agents = [agent("claude-code", AgentState::Ready), codex];
        let choices = choices(None, Some("claude-code"), &agents, &[]);
        assert_eq!(picked(&choices.agents), ["Claude Code"]);
        assert_eq!(choices.agents[0].grayed_out, None);
        assert_eq!(
            choices.agents[1].grayed_out.as_deref(),
            Some("codex needs Node.")
        );
    }

    #[test]
    fn the_models_are_the_agents_then_the_grayed_out_ones() {
        let agents = [agent("claude-code", AgentState::Ready)];
        let shown = sonnet(None);
        let choices = choices(Some(&shown), Some("claude-code"), &agents, &[]);
        assert_eq!(
            labels_of(&choices.models),
            ["The agent's default", "Opus 5.5", "sonnet", "Haiku 4.5"]
        );
        assert_eq!(picked(&choices.models), ["sonnet"]);
        assert_eq!(
            choices.models[3].grayed_out.as_deref(),
            Some("Claude Code doesn't list haiku.")
        );
        assert_eq!(choices.models[2].setting, sonnet(None));
    }

    #[test]
    fn the_efforts_come_from_arms_on_the_same_model() {
        let mut claude = agent("claude-code", AgentState::Ready);
        claude.efforts.clear();
        let agents = [claude];
        let arms = [
            arm_on("claude-code-1", "sonnet", "low"),
            arm_on("claude-code-2", "opus", "max"),
            arm_on("claude-code-3", "sonnet", "low"),
        ];
        let shown = sonnet(Some("high"));
        let choices = choices(Some(&shown), Some("claude-code"), &agents, &arms);
        assert_eq!(
            labels_of(&choices.efforts),
            ["The agent's default", "low", "high"]
        );
        assert_eq!(picked(&choices.efforts), ["high"]);
        assert_eq!(choices.efforts[1].setting, sonnet(Some("low")));
    }

    #[test]
    fn with_no_arm_the_efforts_are_the_ones_the_agent_lists_for_the_model() {
        let agents = [agent("claude-code", AgentState::Ready)];
        let shown = sonnet(None);
        let choices = choices(Some(&shown), Some("claude-code"), &agents, &[]);
        assert_eq!(
            labels_of(&choices.efforts),
            ["The agent's default", "low", "medium"]
        );
        assert_eq!(choices.efforts[2].setting, sonnet(Some("medium")));
    }

    #[test]
    fn a_model_the_agent_hasnt_listed_efforts_for_offers_only_the_default() {
        let agents = [agent("claude-code", AgentState::Ready)];
        let shown = setting("claude-code", Some("haiku"), None);
        let choices = choices(Some(&shown), Some("claude-code"), &agents, &[]);
        assert_eq!(labels_of(&choices.efforts), ["The agent's default"]);
    }

    #[test]
    fn with_no_effort_known_the_agents_default_is_the_only_one() {
        let agents = [agent("claude-code", AgentState::Ready)];
        let choices = choices(None, Some("claude-code"), &agents, &[]);
        assert_eq!(labels_of(&choices.efforts), ["The agent's default"]);
        assert_eq!(picked(&choices.efforts), ["The agent's default"]);
    }

    #[test]
    fn with_no_agent_only_the_agents_show() {
        let agents = [agent("codex", AgentState::NotInstalled)];
        let choices = choices(None, None, &agents, &[]);
        assert_eq!(labels_of(&choices.agents), ["codex"]);
        assert!(choices.models.is_empty());
        assert!(choices.efforts.is_empty());
    }
}
