use tako_protocol::model::GrayedOutModel;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Offer {
    pub models: Vec<String>,
    pub grayed_out: Vec<GrayedOutModel>,
}

pub fn split(agent: &str, profile_models: &[String], listed: Option<&[String]>) -> Offer {
    let Some(listed) = listed else {
        return Offer {
            models: profile_models.to_vec(),
            grayed_out: Vec::new(),
        };
    };
    let (models, missing): (Vec<String>, Vec<String>) = profile_models
        .iter()
        .cloned()
        .partition(|model| listed.contains(model));
    Offer {
        models,
        grayed_out: missing
            .into_iter()
            .map(|model| GrayedOutModel {
                reason: not_listed(agent, &model),
                model,
            })
            .collect(),
    }
}

pub fn not_listed(agent: &str, model: &str) -> String {
    format!("{agent} doesn't list the model `{model}`.")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn before_an_agent_session_offers_the_whole_profile_list() {
        let offer = split("fake", &names(&["big", "small"]), None);
        assert_eq!(offer.models, names(&["big", "small"]));
        assert!(offer.grayed_out.is_empty());
    }

    #[test]
    fn offers_the_models_in_both_lists_and_grays_out_the_rest() {
        let listed = names(&["small", "other"]);
        let offer = split("fake", &names(&["big", "small"]), Some(&listed));
        assert_eq!(offer.models, names(&["small"]));
        assert_eq!(
            offer.grayed_out,
            [GrayedOutModel {
                model: "big".to_string(),
                reason: "fake doesn't list the model `big`.".to_string(),
            }]
        );
    }
}
