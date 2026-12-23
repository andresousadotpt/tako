use std::collections::BTreeMap;

use agent_client_protocol::v1::schema::{
    SessionConfigKind, SessionConfigOption, SessionConfigOptionCategory, SessionConfigSelectOption,
    SessionConfigSelectOptions,
};

pub fn model_option(options: &[SessionConfigOption]) -> Option<&SessionConfigOption> {
    with_category(options, &SessionConfigOptionCategory::Model)
}

pub fn effort_option(options: &[SessionConfigOption]) -> Option<&SessionConfigOption> {
    with_category(options, &SessionConfigOptionCategory::ThoughtLevel)
}

fn with_category<'a>(
    options: &'a [SessionConfigOption],
    category: &SessionConfigOptionCategory,
) -> Option<&'a SessionConfigOption> {
    options
        .iter()
        .find(|option| option.category.as_ref() == Some(category))
}

pub fn values(option: &SessionConfigOption) -> Vec<String> {
    choices(option)
        .into_iter()
        .map(|choice| choice.value.0.to_string())
        .collect()
}

pub fn names(option: &SessionConfigOption) -> BTreeMap<String, String> {
    choices(option)
        .into_iter()
        .filter(|choice| !choice.name.trim().is_empty())
        .map(|choice| (choice.value.0.to_string(), choice.name.trim().to_string()))
        .collect()
}

fn choices(option: &SessionConfigOption) -> Vec<&SessionConfigSelectOption> {
    let SessionConfigKind::Select(select) = &option.kind else {
        return Vec::new();
    };
    match &select.options {
        SessionConfigSelectOptions::Ungrouped(options) => options.iter().collect(),
        SessionConfigSelectOptions::Grouped(groups) => {
            groups.iter().flat_map(|group| &group.options).collect()
        }
        _ => Vec::new(),
    }
}

pub fn current_value(option: &SessionConfigOption) -> Option<String> {
    match &option.kind {
        SessionConfigKind::Select(select) => Some(select.current_value.0.to_string()),
        _ => None,
    }
}

pub fn id(option: &SessionConfigOption) -> String {
    option.id.0.to_string()
}

#[cfg(test)]
mod tests {
    use agent_client_protocol::v1::schema::SessionConfigSelect;

    use super::*;

    fn option(id: &'static str, category: SessionConfigOptionCategory) -> SessionConfigOption {
        let choices = vec![
            SessionConfigSelectOption::new("low", "Low"),
            SessionConfigSelectOption::new("high", "High"),
        ];
        let select = SessionConfigSelect::new("high", choices);
        let mut option = SessionConfigOption::new(id, id, SessionConfigKind::Select(select));
        option.category = Some(category);
        option
    }

    #[test]
    fn finds_the_options_by_category_not_by_id() {
        let options = [
            option("model", SessionConfigOptionCategory::Mode),
            option(
                "reasoning_effort",
                SessionConfigOptionCategory::ThoughtLevel,
            ),
        ];
        assert!(model_option(&options).is_none());
        assert_eq!(
            effort_option(&options).map(id).as_deref(),
            Some("reasoning_effort")
        );
    }

    #[test]
    fn reads_the_values_and_the_current_one() {
        let option = option("effort", SessionConfigOptionCategory::ThoughtLevel);
        assert_eq!(values(&option), ["low", "high"]);
        assert_eq!(current_value(&option).as_deref(), Some("high"));
    }

    #[test]
    fn reads_the_name_of_each_value_and_skips_a_blank_one() {
        let choices = vec![
            SessionConfigSelectOption::new("sonnet", " Sonnet 5.5 "),
            SessionConfigSelectOption::new("haiku", " "),
        ];
        let select = SessionConfigSelect::new("sonnet", choices);
        let option = SessionConfigOption::new("model", "Model", SessionConfigKind::Select(select));
        assert_eq!(
            names(&option),
            BTreeMap::from([("sonnet".to_string(), "Sonnet 5.5".to_string())])
        );
    }
}
