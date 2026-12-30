use jiff::Timestamp;
use jiff::tz::TimeZone;
use tako_protocol::agent::{Agent, AgentCopy, AgentFetching, AgentSource};
use tako_protocol::agent_catalog::{CatalogAgent, CatalogState};

pub const TITLE: &str = "Add an agent";
pub const YOUR_OWN_ACCOUNT: &str =
    "Each one runs on your own account. tako never sees your password.";
pub const TESTED: &str = "Tested with tako";
pub const WE_RAN_THEM: &str = "We ran each one with tako. It knows their modes and settings.";
pub const MORE: &str = "More agents";
pub const NOT_TESTED: &str =
    "From the ACP registry. tako hasn't tested these, and can't pass them your deny rules.";
pub const WHERE_IT_INSTALLS: &str = "Installs into ~/.tako. Nothing else on your Mac changes.";
pub const ADD_WITH_A_FILE: &str = "Add your own with a file";
pub const ADD_YOUR_OWN: &str = "Add your own";
pub const ACP_WORKS_TOO: &str = "An agent that speaks ACP works too. Add it with a file.";
pub const ON_YOUR_MAC: &str = "On your Mac";
pub const INSTALL: &str = "Install";
pub const CANCEL: &str = "Cancel";
pub const TRY_AGAIN: &str = "Try again";
pub const ITS_PAGE: &str = "Its page ↗";
pub const CLOSE: &str = "Close";
pub const ADD_AGENT: &str = "+ Add agent";
pub const FOUND_ON_THIS_MAC: &str = "Agents found on this Mac";
pub const REMOVE: &str = "Remove";
pub const KEEP_IT: &str = "Keep it";
pub const UPDATE: &str = "Update";
pub const SIGN_IN: &str = "Sign in";
pub const SIGNED_OUT: &str = "Signed out. Sign in, and tako picks it up on its own.";
pub const SIGNED_OUT_WITH_NO_SESSION: &str = "Signed out.";
pub const NO_AGENT_YET: &str = "No agent yet";
pub const NEEDS_AN_AGENT: &str = "tako needs an agent";
pub const YOUR_MESSAGE_STAYS: &str =
    "It does the work, on your own account. Your message stays here.";
const YOUR_SIGN_IN_STAYS: &str = "Your sign-in stays.";
const BYTES_IN_A_MEGABYTE: u64 = 1_000_000;

pub fn search(agents: usize) -> String {
    match agents {
        0 => "Search agents".to_string(),
        agents => format!("Search {agents} agents"),
    }
}

pub fn show_all(agents: usize) -> String {
    format!("Show all {agents}")
}

pub fn see_all(agents: usize) -> String {
    match agents {
        0 => "See all agents".to_string(),
        agents => format!("See all {agents} agents"),
    }
}

pub fn no_match(query: &str) -> String {
    format!("No agent matches “{query}”")
}

pub fn offline(read_at: Option<&str>, zone: &TimeZone) -> String {
    let day = read_at.and_then(|read_at| read_at.parse::<Timestamp>().ok());
    match day.map(|day| day.to_zoned_datetime(zone.clone())) {
        Some(day) => format!(
            "You're offline. This list is from {}.",
            day.strftime("%b %-d")
        ),
        None => "You're offline.".to_string(),
    }
}

pub fn megabytes(bytes: u64) -> String {
    format!("{} MB", bytes.div_ceil(BYTES_IN_A_MEGABYTE))
}

pub fn how_far(fetching: Option<&AgentFetching>) -> String {
    let done = fetching.map_or(0, |fetching| fetching.bytes) / BYTES_IN_A_MEGABYTE;
    match fetching.and_then(|fetching| fetching.total_bytes) {
        Some(total) => format!("{done} of {}", megabytes(total)),
        None => format!("{done} MB"),
    }
}

pub fn what_the_card_says(agent: &CatalogAgent) -> String {
    let version = agent.version.as_deref();
    match (agent.state, &agent.reason) {
        (CatalogState::Yours, _) => with_version("Yours", version),
        (CatalogState::Installed, _) => with_version("tako's copy", version),
        (_, Some(reason)) => reason.clone(),
        (_, None) => maker_license_and_size(agent),
    }
}

fn maker_license_and_size(agent: &CatalogAgent) -> String {
    let license = agent.license.as_deref().map(shown_license);
    let size = agent.bytes.map(megabytes);
    let parts = [agent.maker.clone(), license, size];
    parts.into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

fn shown_license(license: &str) -> String {
    let lower = license.to_lowercase();
    if lower == "proprietary" || lower.starts_with("licenseref") || lower.starts_with("see ") {
        "own license".to_string()
    } else {
        license.to_string()
    }
}

pub fn what_the_row_says(agent: &Agent) -> String {
    let version = agent.version.as_deref();
    if agent.source == AgentSource::Installed {
        let now = with_a_v(version.unwrap_or_default());
        return match &agent.update {
            Some(newer) => format!(
                "Not tested with tako · {now}, and {} is out",
                with_a_v(newer)
            ),
            None => format!("Not tested with tako · {now}"),
        };
    }
    match agent.copy {
        Some(AgentCopy::Takos) => with_version("tako's copy", version),
        Some(AgentCopy::Yours) | None => with_version("Yours", version),
    }
}

fn with_version(whose: &str, version: Option<&str>) -> String {
    match version {
        Some(version) => format!("{whose}, {}", with_a_v(version)),
        None => whose.to_string(),
    }
}

fn with_a_v(version: &str) -> String {
    if version.starts_with(|first: char| first.is_ascii_digit()) {
        format!("v{version}")
    } else {
        version.to_string()
    }
}

pub fn remove_question(agent: &str) -> String {
    format!("Remove {agent}?")
}

pub fn what_a_removal_does(arms: usize) -> String {
    match arms {
        0 => YOUR_SIGN_IN_STAYS.to_string(),
        1 => format!("1 arm uses it, and stops. {YOUR_SIGN_IN_STAYS}"),
        arms => format!("{arms} arms use it, and stop. {YOUR_SIGN_IN_STAYS}"),
    }
}

pub fn installing(agent: &str) -> String {
    format!("Installing {agent}")
}

pub fn too_old(agent: &str) -> String {
    format!("Your {agent} is too old")
}

pub fn update_it_or_use_takos(reason: &str) -> String {
    format!("{reason} Update it, or use a copy only for tako.")
}

pub fn get_takos_copy(bytes: Option<u64>) -> String {
    match bytes {
        Some(bytes) => format!("Get tako's copy, {}", megabytes(bytes)),
        None => "Get tako's copy".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use tako_protocol::agent_catalog::CatalogGroup;

    use super::*;

    fn goose(state: CatalogState) -> CatalogAgent {
        CatalogAgent {
            name: "goose".to_string(),
            shown_name: "goose".to_string(),
            group: CatalogGroup::More,
            state,
            reason: None,
            version: Some("1.64.0".to_string()),
            maker: Some("Block".to_string()),
            license: Some("Apache-2.0".to_string()),
            page: None,
            bytes: Some(70_100_000),
        }
    }

    #[test]
    fn a_card_says_who_made_it_or_whose_it_is() {
        let offered = goose(CatalogState::CanInstall);
        assert_eq!(what_the_card_says(&offered), "Block · Apache-2.0 · 71 MB");
        let closed = CatalogAgent {
            license: Some("proprietary".to_string()),
            bytes: None,
            ..offered
        };
        assert_eq!(what_the_card_says(&closed), "Block · own license");
        assert_eq!(
            what_the_card_says(&goose(CatalogState::Yours)),
            "Yours, v1.64.0"
        );
        assert_eq!(
            what_the_card_says(&goose(CatalogState::Installed)),
            "tako's copy, v1.64.0"
        );
    }

    #[test]
    fn a_row_says_whose_copy_it_is_and_what_is_out() {
        let mut agent: Agent = serde_json::from_value(json!({
            "name": "goose",
            "shown_name": "goose",
            "source": "shipped",
            "state": "ready",
            "reason": null,
            "version": "1.64.0",
            "modes": [],
            "models": [],
            "grayed_out_models": [],
            "efforts": [],
            "attach": null,
            "copy": "yours",
        }))
        .unwrap();
        assert_eq!(what_the_row_says(&agent), "Yours, v1.64.0");
        agent.copy = Some(AgentCopy::Takos);
        assert_eq!(what_the_row_says(&agent), "tako's copy, v1.64.0");
        agent.source = AgentSource::Installed;
        assert_eq!(what_the_row_says(&agent), "Not tested with tako · v1.64.0");
        agent.update = Some("1.65.0".to_string());
        assert_eq!(
            what_the_row_says(&agent),
            "Not tested with tako · v1.64.0, and v1.65.0 is out"
        );
    }

    #[test]
    fn a_removal_counts_the_arms_that_stop() {
        assert_eq!(what_a_removal_does(0), "Your sign-in stays.");
        assert_eq!(
            what_a_removal_does(1),
            "1 arm uses it, and stops. Your sign-in stays."
        );
        assert_eq!(
            what_a_removal_does(3),
            "3 arms use it, and stop. Your sign-in stays."
        );
    }

    #[test]
    fn offline_says_how_old_the_list_is() {
        let shown = |read_at| offline(read_at, &TimeZone::UTC);
        assert_eq!(
            shown(Some("2026-12-28T10:00:00Z")),
            "You're offline. This list is from Dec 28."
        );
        assert_eq!(shown(None), "You're offline.");
    }

    #[test]
    fn a_download_says_how_far_it_is() {
        let fetching = |total_bytes| AgentFetching {
            agent: "goose".to_string(),
            bytes: 31_900_000,
            total_bytes,
        };
        assert_eq!(how_far(Some(&fetching(Some(62_000_000)))), "31 of 62 MB");
        assert_eq!(how_far(Some(&fetching(None))), "31 MB");
        assert_eq!(how_far(None), "0 MB");
    }
}
