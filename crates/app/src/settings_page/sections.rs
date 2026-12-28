#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Section {
    General,
    AgentsAndModels,
    McpServers,
    LoopsAndLearning,
    Notifications,
    Dictation,
    KnowledgeLibrary,
    PrivacyAndData,
    TourAndChecklist,
    Integrations,
    Sharing,
}

impl Section {
    pub const ALL: [Section; 11] = [
        Section::General,
        Section::AgentsAndModels,
        Section::McpServers,
        Section::LoopsAndLearning,
        Section::Notifications,
        Section::Dictation,
        Section::KnowledgeLibrary,
        Section::PrivacyAndData,
        Section::TourAndChecklist,
        Section::Integrations,
        Section::Sharing,
    ];

    pub fn built() -> impl Iterator<Item = Section> {
        Section::ALL
            .into_iter()
            .filter(|section| section.is_built())
    }

    pub fn is_built(self) -> bool {
        matches!(
            self,
            Section::General
                | Section::AgentsAndModels
                | Section::LoopsAndLearning
                | Section::KnowledgeLibrary
                | Section::PrivacyAndData
        )
    }

    pub fn label(self) -> &'static str {
        match self {
            Section::General => "General",
            Section::AgentsAndModels => "Agents and models",
            Section::McpServers => "MCP servers",
            Section::LoopsAndLearning => "Loops and learning",
            Section::Notifications => "Notifications",
            Section::Dictation => "Dictation",
            Section::KnowledgeLibrary => "Knowledge library",
            Section::PrivacyAndData => "Privacy and data",
            Section::TourAndChecklist => "Tour and checklist",
            Section::Integrations => "Integrations",
            Section::Sharing => "Sharing",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Section::General => "settings-general",
            Section::AgentsAndModels => "settings-agents-and-models",
            Section::McpServers => "settings-mcp-servers",
            Section::LoopsAndLearning => "settings-loops-and-learning",
            Section::Notifications => "settings-notifications",
            Section::Dictation => "settings-dictation",
            Section::KnowledgeLibrary => "settings-knowledge-library",
            Section::PrivacyAndData => "settings-privacy-and-data",
            Section::TourAndChecklist => "settings-tour-and-checklist",
            Section::Integrations => "settings-integrations",
            Section::Sharing => "settings-sharing",
        }
    }
}
