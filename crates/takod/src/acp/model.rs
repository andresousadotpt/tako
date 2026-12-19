use agent_client_protocol::v1::schema::{
    SessionConfigKind, SessionConfigOption, SessionConfigOptionCategory, SessionConfigSelectOptions,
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
    let SessionConfigKind::Select(select) = &option.kind else {
        return Vec::new();
    };
    match &select.options {
        SessionConfigSelectOptions::Ungrouped(options) => options
            .iter()
            .map(|option| option.value.0.to_string())
            .collect(),
        SessionConfigSelectOptions::Grouped(groups) => groups
            .iter()
            .flat_map(|group| &group.options)
            .map(|option| option.value.0.to_string())
            .collect(),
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
    use agent_client_protocol::v1::schema::{SessionConfigSelect, SessionConfigSelectOption};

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
}
