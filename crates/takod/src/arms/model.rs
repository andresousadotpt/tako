use agent_client_protocol::Error;
use agent_client_protocol::v1::schema::{SessionConfigOption, SessionId};
use tako_protocol::arm::ArmId;
use tako_protocol::model::{ArmModel, ModelEfforts};

use crate::acp::client::AcpClient;
use crate::acp::model::{current_value, effort_option, id, model_option, names, values};
use crate::acp::older_models;
use crate::model_settings::Resolved;
use crate::model_settings::offer::{self, ModelNames};

const EFFORTS_FROM_THE_LOWEST: [&str; 5] = ["none", "minimal", "low", "medium", "high"];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModelPlan {
    pub resolved: Option<Resolved>,
    pub profile_models: Vec<String>,
    pub known_names: ModelNames,
    pub effort: EffortChoice,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum EffortChoice {
    #[default]
    AsYouSetIt,
    Lowest,
}

#[derive(Debug)]
pub enum ModelFailure {
    Agent(Error),
    NotOffered(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Step {
    Set { option: String, value: String },
    Keep,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Applied {
    pub model: Option<String>,
    pub effort: Option<String>,
    pub listed: Option<Vec<String>>,
    pub efforts: Vec<ModelEfforts>,
    pub names: ModelNames,
    reasons: Vec<String>,
}

impl ModelPlan {
    fn name(&self) -> Option<&str> {
        self.resolved.as_ref()?.setting.name.as_deref()
    }

    fn effort(&self) -> Option<&str> {
        self.resolved.as_ref()?.setting.effort.as_deref()
    }
}

impl Applied {
    pub fn notice(&self, arm: &ArmId, agent: &str, shown_name: &str, plan: &ModelPlan) -> ArmModel {
        let offer = offer::split(
            shown_name,
            &plan.profile_models,
            self.listed.as_deref(),
            &self.names,
        );
        ArmModel {
            arm: arm.clone(),
            agent: agent.to_string(),
            model: self.model.clone(),
            effort: self.effort.clone(),
            from: plan.resolved.as_ref().map(|resolved| resolved.from),
            reason: (!self.reasons.is_empty()).then(|| self.reasons.join(" ")),
            grayed_out: offer.grayed_out,
        }
    }
}

pub async fn apply(
    client: &AcpClient,
    session: &SessionId,
    agent: &str,
    plan: &ModelPlan,
    options: Vec<SessionConfigOption>,
) -> Result<Applied, ModelFailure> {
    let mut reasons = Vec::new();
    let mut options = options;
    let mut efforts: Vec<ModelEfforts> = model_efforts(&options).into_iter().collect();
    let mut known_names = plan.known_names.clone();
    known_names.extend(model_option(&options).map(names).unwrap_or_default());
    if let Step::Set { option, value } =
        model_step(agent, plan, &known_names, &options).map_err(ModelFailure::NotOffered)?
    {
        options = set(client, session, &option, &value, &options).await?;
        if current(model_option(&options)).as_deref() != Some(value.as_str()) {
            return Err(ModelFailure::NotOffered(not_taken(
                agent,
                &value,
                &known_names,
            )));
        }
        efforts.extend(model_efforts(&options));
    }
    if plan.name().is_some() && model_option(&options).is_none() {
        reasons.push(format!("{agent} lists no models, so it picks its own."));
    }
    let (step, reason) = match plan.effort {
        EffortChoice::AsYouSetIt => effort_step(agent, plan.effort(), &options),
        EffortChoice::Lowest => effort_step(agent, lowest_effort(&options).as_deref(), &options),
    };
    reasons.extend(reason);
    if let Step::Set { option, value } = step {
        options = set(client, session, &option, &value, &options).await?;
        if current(effort_option(&options)).as_deref() != Some(value.as_str()) {
            reasons.push(effort_fallback(agent, &value));
        }
    }
    Ok(Applied {
        model: current(model_option(&options)),
        effort: current(effort_option(&options)),
        listed: model_option(&options).map(values),
        efforts,
        names: known_names,
        reasons,
    })
}

fn model_efforts(options: &[SessionConfigOption]) -> Option<ModelEfforts> {
    Some(ModelEfforts {
        model: current(model_option(options))?,
        efforts: effort_option(options).map(values).unwrap_or_default(),
    })
}

async fn set(
    client: &AcpClient,
    session: &SessionId,
    option: &str,
    value: &str,
    options: &[SessionConfigOption],
) -> Result<Vec<SessionConfigOption>, ModelFailure> {
    if older_models::is_the_option(option) {
        return client
            .set_older_model(session, value)
            .await
            .map(|()| older_models::switched_to(value, options))
            .map_err(ModelFailure::Agent);
    }
    client
        .set_config_option(session, option, value)
        .await
        .map_err(ModelFailure::Agent)
}

fn current(option: Option<&SessionConfigOption>) -> Option<String> {
    option.and_then(current_value)
}

fn model_step(
    agent: &str,
    plan: &ModelPlan,
    names: &ModelNames,
    options: &[SessionConfigOption],
) -> Result<Step, String> {
    let Some(name) = plan.name() else {
        return Ok(Step::Keep);
    };
    if !plan.profile_models.is_empty() && !plan.profile_models.iter().any(|model| model == name) {
        return Err(format!(
            "The model `{name}` isn't in the models list of {agent}'s profile."
        ));
    }
    let Some(option) = model_option(options) else {
        return Ok(Step::Keep);
    };
    if !values(option).iter().any(|value| value == name) {
        return Err(offer::not_listed(agent, name, names));
    }
    Ok(Step::Set {
        option: id(option),
        value: name.to_string(),
    })
}

fn effort_step(
    agent: &str,
    effort: Option<&str>,
    options: &[SessionConfigOption],
) -> (Step, Option<String>) {
    let Some(effort) = effort else {
        return (Step::Keep, None);
    };
    let Some(option) = effort_option(options) else {
        return (
            Step::Keep,
            Some(format!(
                "{agent} lists no effort levels, so it picks its own."
            )),
        );
    };
    if !values(option).iter().any(|value| value == effort) {
        return (Step::Keep, Some(effort_fallback(agent, effort)));
    }
    let set = Step::Set {
        option: id(option),
        value: effort.to_string(),
    };
    (set, None)
}

fn lowest_effort(options: &[SessionConfigOption]) -> Option<String> {
    let offered = values(effort_option(options)?);
    let lowest = EFFORTS_FROM_THE_LOWEST.iter();
    lowest
        .map(|effort| effort.to_string())
        .find(|effort| offered.contains(effort))
}

fn not_taken(agent: &str, model: &str, names: &ModelNames) -> String {
    let model = offer::shown(model, names);
    format!("{agent} didn't switch to the model {model}.")
}

fn effort_fallback(agent: &str, effort: &str) -> String {
    format!(
        "{agent} doesn't offer the effort `{effort}` for this model, so it runs on its default effort."
    )
}

#[cfg(test)]
mod tests {
    use agent_client_protocol::v1::schema::{
        SessionConfigKind, SessionConfigOptionCategory, SessionConfigSelect,
        SessionConfigSelectOption,
    };
    use tako_protocol::model::{ModelSetting, ModelSource};

    use super::*;

    fn option(
        id: &'static str,
        category: SessionConfigOptionCategory,
        values: &[&'static str],
    ) -> SessionConfigOption {
        let choices: Vec<SessionConfigSelectOption> = values
            .iter()
            .map(|value| SessionConfigSelectOption::new(*value, *value))
            .collect();
        let select = SessionConfigSelect::new(values[0], choices);
        let mut option = SessionConfigOption::new(id, id, SessionConfigKind::Select(select));
        option.category = Some(category);
        option
    }

    fn options() -> Vec<SessionConfigOption> {
        vec![
            option(
                "model",
                SessionConfigOptionCategory::Model,
                &["big", "small"],
            ),
            option(
                "effort",
                SessionConfigOptionCategory::ThoughtLevel,
                &["medium", "low"],
            ),
        ]
    }

    fn plan(name: Option<&str>, effort: Option<&str>, profile: &[&str]) -> ModelPlan {
        ModelPlan {
            resolved: Some(Resolved {
                setting: ModelSetting {
                    agent: None,
                    name: name.map(str::to_string),
                    effort: effort.map(str::to_string),
                },
                from: ModelSource::Session,
            }),
            profile_models: profile.iter().map(|model| model.to_string()).collect(),
            known_names: ModelNames::new(),
            effort: EffortChoice::default(),
        }
    }

    #[test]
    fn the_lowest_effort_is_found_in_any_order() {
        assert_eq!(lowest_effort(&options()).as_deref(), Some("low"));
        assert_eq!(lowest_effort(&options()[..1]), None);
        let unknown = option(
            "effort",
            SessionConfigOptionCategory::ThoughtLevel,
            &["fast"],
        );
        assert_eq!(lowest_effort(&[unknown]), None);
    }

    #[test]
    fn sets_a_model_the_agent_lists() {
        let step = model_step(
            "fake",
            &plan(Some("small"), None, &[]),
            &ModelNames::new(),
            &options(),
        );
        assert_eq!(
            step,
            Ok(Step::Set {
                option: "model".to_string(),
                value: "small".to_string(),
            })
        );
    }

    #[test]
    fn a_model_the_agent_doesnt_list_names_the_model() {
        let plan = plan(Some("huge"), None, &[]);
        let error = |names| model_step("fake", &plan, &names, &options()).unwrap_err();
        assert_eq!(
            error(ModelNames::new()),
            "fake doesn't list the model `huge`."
        );
        let known = ModelNames::from([("huge".to_string(), "Huge 2".to_string())]);
        assert_eq!(error(known), "fake doesn't list the model Huge 2.");
    }

    #[test]
    fn a_model_outside_the_profile_list_names_the_model() {
        let error = model_step(
            "fake",
            &plan(Some("big"), None, &["small"]),
            &ModelNames::new(),
            &options(),
        )
        .unwrap_err();
        assert_eq!(
            error,
            "The model `big` isn't in the models list of fake's profile."
        );
    }

    #[test]
    fn no_name_keeps_the_agents_model() {
        let step = model_step(
            "fake",
            &plan(None, Some("low"), &[]),
            &ModelNames::new(),
            &options(),
        );
        assert_eq!(step, Ok(Step::Keep));
    }

    #[test]
    fn an_agent_with_no_model_option_keeps_its_own() {
        let step = model_step(
            "fake",
            &plan(Some("small"), None, &[]),
            &ModelNames::new(),
            &[],
        );
        assert_eq!(step, Ok(Step::Keep));
    }

    #[test]
    fn sets_an_effort_the_agent_lists() {
        let (step, reason) = effort_step("fake", Some("low"), &options());
        assert_eq!(
            step,
            Step::Set {
                option: "effort".to_string(),
                value: "low".to_string(),
            }
        );
        assert_eq!(reason, None);
    }

    #[test]
    fn an_effort_the_agent_doesnt_list_falls_back_and_says_so() {
        let (step, reason) = effort_step("fake", Some("max"), &options());
        assert_eq!(step, Step::Keep);
        assert_eq!(
            reason.as_deref(),
            Some(
                "fake doesn't offer the effort `max` for this model, so it runs on its default effort."
            )
        );
    }

    #[test]
    fn reads_the_efforts_the_agent_lists_for_its_current_model() {
        assert_eq!(
            model_efforts(&options()),
            Some(ModelEfforts {
                model: "big".to_string(),
                efforts: vec!["medium".to_string(), "low".to_string()],
            })
        );
    }

    #[test]
    fn a_model_with_no_effort_option_has_no_efforts() {
        let only_model = &options()[..1];
        assert_eq!(
            model_efforts(only_model).map(|listed| listed.efforts),
            Some(Vec::new())
        );
    }

    #[test]
    fn with_no_model_option_the_efforts_belong_to_no_model() {
        let only_effort = &options()[1..];
        assert_eq!(model_efforts(only_effort), None);
    }

    #[test]
    fn the_notice_names_the_level_and_grays_out_unlisted_models() {
        let applied = Applied {
            model: Some("small".to_string()),
            effort: Some("medium".to_string()),
            listed: Some(vec!["small".to_string()]),
            efforts: Vec::new(),
            names: ModelNames::new(),
            reasons: vec!["One.".to_string(), "Two.".to_string()],
        };
        let plan = plan(Some("small"), None, &["big", "small"]);
        let notice = applied.notice(&ArmId("fake-1".to_string()), "fake", "Fake", &plan);
        assert_eq!(notice.from, Some(ModelSource::Session));
        assert_eq!(notice.reason.as_deref(), Some("One. Two."));
        assert_eq!(notice.grayed_out[0].model, "big");
    }
}
