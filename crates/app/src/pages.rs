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
}

pub struct EmptyState {
    pub title: &'static str,
    pub body: &'static str,
}

pub const NO_SESSION: EmptyState = EmptyState {
    title: "What are we working on?",
    body: "Run tako <folder> in your terminal to start a session.",
};

pub const NO_SESSIONS_YET: &str = "No sessions yet";

impl Page {
    pub const ALL: [Page; 7] = [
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
        }
    }

    pub fn empty_state(self) -> EmptyState {
        match self {
            Page::ArmsAndLoops => EmptyState {
                title: "No custom arms yet",
                body: "The default arms run every loop. Build your own, global or for this repo, when you need one.",
            },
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
            Page::Repos => EmptyState {
                title: "No repos yet",
                body: "A repo shows up here the first time a session opens one of its folders.",
            },
        }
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
            .map(|page| page.empty_state().title)
            .collect();
        assert_eq!(ids.len(), Page::ALL.len());
        assert_eq!(labels.len(), Page::ALL.len());
        assert_eq!(titles.len(), Page::ALL.len());
    }
}
