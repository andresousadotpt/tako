use std::collections::BTreeMap;

use tako_protocol::model::GrayedOutModel;

pub type ModelNames = BTreeMap<String, String>;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Offer {
    pub models: Vec<String>,
    pub grayed_out: Vec<GrayedOutModel>,
}

pub fn split(
    agent: &str,
    profile_models: &[String],
    listed: Option<&[String]>,
    names: &ModelNames,
) -> Offer {
    let Some(listed) = listed else {
        return Offer {
            models: profile_models.to_vec(),
            grayed_out: Vec::new(),
        };
    };
    if profile_models.is_empty() {
        return Offer {
            models: listed.to_vec(),
            grayed_out: Vec::new(),
        };
    }
    let (models, missing): (Vec<String>, Vec<String>) = profile_models
        .iter()
        .cloned()
        .partition(|model| listed.contains(model));
    Offer {
        models,
        grayed_out: missing
            .into_iter()
            .map(|model| GrayedOutModel {
                reason: not_listed(agent, &model, names),
                model,
            })
            .collect(),
    }
}

pub fn not_listed(agent: &str, model: &str, names: &ModelNames) -> String {
    format!("{agent} doesn't list the model {}.", shown(model, names))
}

pub fn shown(model: &str, names: &ModelNames) -> String {
    names
        .get(model)
        .cloned()
        .unwrap_or_else(|| format!("`{model}`"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn before_an_agent_session_offers_the_whole_profile_list() {
        let offer = split("fake", &names(&["big", "small"]), None, &ModelNames::new());
        assert_eq!(offer.models, names(&["big", "small"]));
        assert!(offer.grayed_out.is_empty());
    }

    #[test]
    fn a_profile_with_no_list_offers_what_the_agent_lists() {
        let listed = names(&["auto", "flash"]);
        let offer = split("fake", &[], Some(&listed), &ModelNames::new());
        assert_eq!(offer.models, listed);
        assert!(offer.grayed_out.is_empty());
    }

    #[test]
    fn offers_the_models_in_both_lists_and_grays_out_the_rest() {
        let listed = names(&["small", "other"]);
        let offer = split(
            "fake",
            &names(&["big", "small"]),
            Some(&listed),
            &ModelNames::new(),
        );
        assert_eq!(offer.models, names(&["small"]));
        assert_eq!(
            offer.grayed_out,
            [GrayedOutModel {
                model: "big".to_string(),
                reason: "fake doesn't list the model `big`.".to_string(),
            }]
        );
    }

    #[test]
    fn a_grayed_out_reason_has_the_name_the_agent_once_reported() {
        let known = ModelNames::from([("big".to_string(), "Big 2".to_string())]);
        let offer = split("fake", &names(&["big"]), Some(&[]), &known);
        assert_eq!(
            offer.grayed_out,
            [GrayedOutModel {
                model: "big".to_string(),
                reason: "fake doesn't list the model Big 2.".to_string(),
            }]
        );
    }
}
