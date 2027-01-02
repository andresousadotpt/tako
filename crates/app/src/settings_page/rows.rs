use crate::settings_page::labels;
use crate::settings_page::sections::Section;
use crate::settings_page::values::{FontPicker, Picker};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    Pictures(Picker),
    Font(FontPicker),
    Shortcut,
    TakoCommand,
    YourMac(AboutYourMac),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AboutYourMac {
    TakoHome,
    Indexes,
    DiskEncryption,
    YourAgents,
    RemoveSecrets,
    LearnerModel,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Row {
    pub id: &'static str,
    pub section: Section,
    pub group: &'static str,
    pub name: &'static str,
    pub detail: &'static str,
    pub words: &'static str,
    pub control: Control,
}

const APP: &str = "App";
const SYNTAX_THEME: &str = "Syntax theme";
const EDITOR: &str = "Editor";
const COMMAND_LINE: &str = "Command line";
const LEARNING: &str = "Learning";
const YOUR_FILES: &str = "Your files";
const WHAT_LEAVES: &str = "What leaves your Mac";
const START_OVER: &str = "Start over";

pub const ROWS: [Row; 21] = [
    Row {
        id: "setting-appearance",
        section: Section::General,
        group: APP,
        name: "Appearance",
        detail: "",
        words: "theme mode color light dark same as macos",
        control: Control::Pictures(Picker::Appearance),
    },
    Row {
        id: "setting-ui-font",
        section: Section::General,
        group: APP,
        name: "UI font",
        detail: "",
        words: "text typeface",
        control: Control::Font(FontPicker::Ui),
    },
    Row {
        id: "setting-code-font",
        section: Section::General,
        group: APP,
        name: "Code font",
        detail: "",
        words: "text typeface mono editor terminal",
        control: Control::Font(FontPicker::Code),
    },
    Row {
        id: "setting-open-from-any-app",
        section: Section::General,
        group: APP,
        name: "Open tako from any app",
        detail: "",
        words: "shortcut hotkey keyboard key command palette",
        control: Control::Shortcut,
    },
    Row {
        id: "setting-menu-bar-practice",
        section: Section::General,
        group: APP,
        name: "Practice in the menu bar",
        detail: "One question in the menu while arms work. Click it to start a flash round.",
        words: "tray icon status item menu question quiz learning",
        control: Control::Pictures(Picker::MenuBarPractice),
    },
    Row {
        id: "setting-light-syntax-theme",
        section: Section::General,
        group: SYNTAX_THEME,
        name: "Light",
        detail: "",
        words: "highlight code colors",
        control: Control::Pictures(Picker::LightSyntaxTheme),
    },
    Row {
        id: "setting-dark-syntax-theme",
        section: Section::General,
        group: SYNTAX_THEME,
        name: "Dark",
        detail: "",
        words: "highlight code colors",
        control: Control::Pictures(Picker::DarkSyntaxTheme),
    },
    Row {
        id: "setting-completion",
        section: Section::General,
        group: EDITOR,
        name: "Completion",
        detail: "In a blank, only ⌃Space opens the list.",
        words: "autocomplete suggestions names language server editor",
        control: Control::Pictures(Picker::Completion),
    },
    Row {
        id: "setting-inlay-hints",
        section: Section::General,
        group: EDITOR,
        name: "Inlay hints",
        detail: "Also in the editor's menu.",
        words: "types parameter names language server",
        control: Control::Pictures(Picker::InlayHints),
    },
    Row {
        id: "setting-semantic-colors",
        section: Section::General,
        group: EDITOR,
        name: "Semantic colors",
        detail: "From the language server.",
        words: "highlight syntax types constants functions editor",
        control: Control::Pictures(Picker::SemanticColors),
    },
    Row {
        id: "setting-tako-command",
        section: Section::General,
        group: COMMAND_LINE,
        name: "tako command",
        detail: "",
        words: "terminal cli install shell attach folder session",
        control: Control::TakoCommand,
    },
    Row {
        id: "setting-flash-rounds",
        section: Section::LoopsAndLearning,
        group: LEARNING,
        name: "Flash rounds",
        detail: "3 quick practice items while arms work. No new item comes when the arms finish.",
        words: "review questions quiz wait",
        control: Control::Pictures(Picker::FlashRounds),
    },
    Row {
        id: "setting-ghost-prediction",
        section: Section::LoopsAndLearning,
        group: LEARNING,
        name: "Ghost prediction",
        detail: "After you write a line, the agent's version shows. Yours comes first.",
        words: "guess suggestion hints next line editor",
        control: Control::Pictures(Picker::GhostPrediction),
    },
    Row {
        id: "setting-no-ai-drills",
        section: Section::LoopsAndLearning,
        group: LEARNING,
        name: "No-AI drills",
        detail: "Now and then, rebuild a small function of yours in 5 minutes, with no help.",
        words: "practice test code from memory",
        control: Control::Pictures(Picker::NoAiDrills),
    },
    Row {
        id: "setting-tako-home",
        section: Section::PrivacyAndData,
        group: YOUR_FILES,
        name: "~/.tako",
        detail: "",
        words: "size disk space folder finder worktrees sessions agents notes",
        control: Control::YourMac(AboutYourMac::TakoHome),
    },
    Row {
        id: "setting-indexes",
        section: Section::PrivacyAndData,
        group: YOUR_FILES,
        name: "Indexes",
        detail: "Search runs on them. tako rebuilds them from your files, so you lose nothing.",
        words: "rebuild cache",
        control: Control::YourMac(AboutYourMac::Indexes),
    },
    Row {
        id: "setting-disk-encryption",
        section: Section::PrivacyAndData,
        group: YOUR_FILES,
        name: "Disk encryption",
        detail: "FileVault protects your files when your Mac is off.",
        words: "security",
        control: Control::YourMac(AboutYourMac::DiskEncryption),
    },
    Row {
        id: "setting-your-agents",
        section: Section::PrivacyAndData,
        group: WHAT_LEAVES,
        name: "Your agents",
        detail: "Each one sends to its own provider.",
        words: "cloud privacy prompts code claude codex",
        control: Control::YourMac(AboutYourMac::YourAgents),
    },
    Row {
        id: "setting-crash-reports",
        section: Section::PrivacyAndData,
        group: WHAT_LEAVES,
        name: "Crash reports",
        detail: "They stay in ~/.tako/crashes until you agree to send them.",
        words: "cloud privacy github issue",
        control: Control::Pictures(Picker::CrashReports),
    },
    Row {
        id: "setting-remove-secrets",
        section: Section::PrivacyAndData,
        group: WHAT_LEAVES,
        name: "Remove secrets from Ask an agent",
        detail: "Always on",
        words: "cloud privacy passwords tokens keys redact",
        control: Control::YourMac(AboutYourMac::RemoveSecrets),
    },
    Row {
        id: "setting-learner-model",
        section: Section::PrivacyAndData,
        group: START_OVER,
        name: "Reset the learner model",
        detail: "The brain map goes back to fog. Practice items and business knowledge stay.",
        words: "forget delete clear learning levels",
        control: Control::YourMac(AboutYourMac::LearnerModel),
    },
];

impl Row {
    pub fn full_name(&self) -> String {
        match self.group {
            SYNTAX_THEME => format!("{}: {}", self.group, self.name),
            _ => self.name.to_string(),
        }
    }
}

pub fn names_in(section: Section) -> impl Iterator<Item = String> {
    ROWS.iter()
        .filter(move |row| row.section == section)
        .map(Row::full_name)
}

pub struct Block {
    pub heading: &'static str,
    pub note: Option<&'static str>,
    pub rows: Vec<&'static Row>,
}

pub fn of(section: Section) -> Vec<Block> {
    let rows = ROWS.iter().filter(|row| row.section == section);
    let mut blocks = in_blocks(rows, |row| row.group);
    for block in &mut blocks {
        block.note = (block.heading == SYNTAX_THEME).then_some(labels::ADD_YOUR_OWN);
    }
    blocks
}

pub fn matching(query: &str) -> Vec<&'static Row> {
    let query = query.to_lowercase();
    ROWS.iter()
        .filter(|row| {
            let text = format!("{} {} {}", row.full_name(), row.detail, row.words).to_lowercase();
            query.split_whitespace().all(|word| text.contains(word))
        })
        .collect()
}

pub fn by_section(rows: &[&'static Row]) -> Vec<Block> {
    in_blocks(rows.iter().copied(), |row| row.section.label())
}

fn in_blocks(
    rows: impl Iterator<Item = &'static Row>,
    heading: fn(&Row) -> &'static str,
) -> Vec<Block> {
    let mut blocks: Vec<Block> = Vec::new();
    for row in rows {
        let heading = heading(row);
        match blocks.last_mut().filter(|block| block.heading == heading) {
            Some(block) => block.rows.push(row),
            None => blocks.push(Block {
                heading,
                note: None,
                rows: vec![row],
            }),
        }
    }
    blocks
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    fn names(rows: &[&'static Row]) -> Vec<String> {
        rows.iter().map(|row| row.full_name()).collect()
    }

    #[test]
    fn each_row_has_its_own_id_and_sits_in_a_built_section() {
        let ids: HashSet<_> = ROWS.iter().map(|row| row.id).collect();
        assert_eq!(ids.len(), ROWS.len());
        assert!(ROWS.iter().all(|row| row.section.is_built()));
    }

    #[test]
    fn every_built_section_has_rows() {
        let with_rows = Section::built().filter(|section| {
            !matches!(
                section,
                Section::KnowledgeLibrary | Section::AgentsAndModels
            )
        });
        for section in with_rows {
            assert!(!of(section).is_empty(), "{section:?}");
        }
    }

    #[test]
    fn a_section_shows_its_groups_in_order() {
        let headings: Vec<_> = of(Section::General)
            .iter()
            .map(|block| block.heading)
            .collect();
        assert_eq!(headings, [APP, SYNTAX_THEME, EDITOR, COMMAND_LINE]);
    }

    #[test]
    fn a_search_looks_at_the_name_the_text_and_more_words() {
        assert_eq!(names(&matching("inlay HINTS")), ["Inlay hints"]);
        assert_eq!(names(&matching("hotkey")), ["Open tako from any app"]);
        assert_eq!(
            names(&matching("dark")),
            ["Appearance", "Syntax theme: Dark"]
        );
        assert!(matching("wifi").is_empty());
    }

    #[test]
    fn a_search_puts_rows_under_their_section() {
        let found = matching("editor");
        let blocks = by_section(&found);
        let headings: Vec<_> = blocks.iter().map(|block| block.heading).collect();
        assert_eq!(headings, ["General", "Loops and learning"]);
    }
}
