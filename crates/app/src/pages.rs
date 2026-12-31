use gpui_component::IconName;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    ArmsAndLoops,
    Bots,
    Schedules,
    BrainMap,
    Notes,
    Practice,
    Repos,
    Progress,
}

pub struct EmptyState {
    pub title: &'static str,
    pub body: &'static str,
}

pub const NO_SESSIONS_YET: EmptyState = EmptyState {
    title: "No sessions yet",
    body: "Send your first message, and its session shows up here.",
};

impl Page {
    pub const ALL: [Page; 8] = [
        Page::ArmsAndLoops,
        Page::Bots,
        Page::Schedules,
        Page::BrainMap,
        Page::Notes,
        Page::Practice,
        Page::Repos,
        Page::Progress,
    ];

    pub const IN_THE_NAV: [Page; 7] = [
        Page::ArmsAndLoops,
        Page::Bots,
        Page::Schedules,
        Page::BrainMap,
        Page::Notes,
        Page::Practice,
        Page::Repos,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Page::ArmsAndLoops => "Arms and loops",
            Page::Bots => "Bots",
            Page::Schedules => "Schedules",
            Page::BrainMap => "Brain map",
            Page::Notes => "Notes",
            Page::Practice => "Practice",
            Page::Repos => "Repos",
            Page::Progress => "Progress",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Page::ArmsAndLoops => "page-arms-and-loops",
            Page::Bots => "page-bots",
            Page::Schedules => "page-schedules",
            Page::BrainMap => "page-brain-map",
            Page::Notes => "page-notes",
            Page::Practice => "page-practice",
            Page::Repos => "page-repos",
            Page::Progress => "page-progress",
        }
    }

    pub fn icon(self) -> IconName {
        match self {
            Page::ArmsAndLoops => IconName::Network,
            Page::Bots => IconName::Bot,
            Page::Schedules => IconName::Calendar,
            Page::BrainMap => IconName::Map,
            Page::Notes => IconName::FileText,
            Page::Practice => IconName::Star,
            Page::Repos => IconName::Folder,
            Page::Progress => IconName::ChartPie,
        }
    }

    pub fn empty_state(self) -> Option<EmptyState> {
        let empty_state = match self {
            Page::ArmsAndLoops | Page::Repos | Page::Progress => return None,
            Page::Bots => EmptyState {
                title: "No bots yet",
                body: "Give a bot a goal, and it works until it's done.",
            },
            Page::Schedules => EmptyState {
                title: "No schedules yet",
                body: "A schedule runs the same script at set times, like cron. For a goal that needs judgment, use a bot.",
            },
            Page::BrainMap => EmptyState {
                title: "No repos on the map yet",
                body: "The graph fills in as you work across repos. Open a folder in a session to add one.",
            },
            Page::Notes => EmptyState {
                title: "No notes yet",
                body: "Write down anything you want to keep, in Markdown. Your own words help you remember.",
            },
            Page::Practice => EmptyState {
                title: "Nothing to practice yet",
                body: "Practice items come from your own guesses and gaps. Finish a session, and the first ones show up here.",
            },
        };
        Some(empty_state)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn each_page_has_its_own_id_label_and_empty_title() {
        let ids: HashSet<_> = Page::ALL.iter().map(|page| page.id()).collect();
        let labels: HashSet<_> = Page::ALL.iter().map(|page| page.label()).collect();
        let titles: HashSet<_> = Page::ALL
            .iter()
            .filter_map(|page| page.empty_state())
            .map(|empty_state| empty_state.title)
            .collect();
        assert_eq!(ids.len(), Page::ALL.len());
        assert_eq!(labels.len(), Page::ALL.len());
        assert_eq!(titles.len(), Page::ALL.len() - 3);
    }
}
