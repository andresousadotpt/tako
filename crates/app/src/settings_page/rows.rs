use crate::settings_page::sections::Section;
use crate::settings_page::values::{Picker, Switch};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    Pick(Picker),
    PickForLightAndDark { light: Picker, dark: Picker },
    Shortcut,
    Switch(Switch),
    TakoCommand,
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
const EDITOR: &str = "Editor";
const COMMAND_LINE: &str = "Command line";
const LEARNING: &str = "Learning";

pub const ROWS: [Row; 10] = [
    Row {
        id: "setting-appearance",
        section: Section::General,
        group: APP,
        name: "Appearance",
        detail: "Light, dark, or the same as macOS.",
        words: "theme mode color",
        control: Control::Pick(Picker::Appearance),
    },
    Row {
        id: "setting-ui-font",
        section: Section::General,
        group: APP,
        name: "UI font",
        detail: "Any font on your Mac.",
        words: "text typeface",
        control: Control::Pick(Picker::UiFont),
    },
    Row {
        id: "setting-code-font",
        section: Section::General,
        group: APP,
        name: "Code font",
        detail: "For code, the editor, and the terminal.",
        words: "text typeface mono",
        control: Control::Pick(Picker::CodeFont),
    },
    Row {
        id: "setting-syntax-theme",
        section: Section::General,
        group: APP,
        name: "Syntax theme",
        detail: "The colors of code. Add your own in ~/.tako/syntax-themes.",
        words: "highlight light dark",
        control: Control::PickForLightAndDark {
            light: Picker::LightSyntaxTheme,
            dark: Picker::DarkSyntaxTheme,
        },
    },
    Row {
        id: "setting-open-from-any-app",
        section: Section::General,
        group: APP,
        name: "Open tako from any app",
        detail: "Opens the command palette on top of what you're doing.",
        words: "shortcut hotkey keyboard key",
        control: Control::Shortcut,
    },
    Row {
        id: "setting-completion",
        section: Section::General,
        group: EDITOR,
        name: "Completion",
        detail: "Names from the language server. In a blank, only ⌃Space opens the list.",
        words: "autocomplete suggestions",
        control: Control::Pick(Picker::Completion),
    },
    Row {
        id: "setting-inlay-hints",
        section: Section::General,
        group: EDITOR,
        name: "Inlay hints",
        detail: "Shows types and parameter names in the code. Also in the editor's menu.",
        words: "",
        control: Control::Switch(Switch::InlayHints),
    },
    Row {
        id: "setting-semantic-colors",
        section: Section::General,
        group: EDITOR,
        name: "Semantic colors",
        detail: "The language server colors types, constants, and functions.",
        words: "highlight syntax",
        control: Control::Switch(Switch::SemanticColors),
    },
    Row {
        id: "setting-tako-command",
        section: Section::General,
        group: COMMAND_LINE,
        name: "tako command",
        detail: "Run tako in a folder to start a session there. tako attach opens an arm in the agent's own CLI.",
        words: "terminal cli install shell",
        control: Control::TakoCommand,
    },
    Row {
        id: "setting-ghost-prediction",
        section: Section::LoopsAndLearning,
        group: LEARNING,
        name: "Ghost prediction",
        detail: "In the editor, the agent's next line shows only after you type yours.",
        words: "guess suggestion hints",
        control: Control::Switch(Switch::GhostPrediction),
    },
];

pub fn names_in(section: Section) -> impl Iterator<Item = &'static str> {
    ROWS.iter()
        .filter(move |row| row.section == section)
        .map(|row| row.name)
}

pub struct Block {
    pub heading: &'static str,
    pub rows: Vec<&'static Row>,
}

pub fn of(section: Section) -> Vec<Block> {
    let rows = ROWS.iter().filter(|row| row.section == section);
    in_blocks(rows, |row| row.group)
}

pub fn matching(query: &str) -> Vec<&'static Row> {
    let query = query.to_lowercase();
    ROWS.iter()
        .filter(|row| {
            let text = format!("{} {} {}", row.name, row.detail, row.words).to_lowercase();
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

    fn names(rows: &[&'static Row]) -> Vec<&'static str> {
        rows.iter().map(|row| row.name).collect()
    }

    #[test]
    fn each_row_has_its_own_id_and_sits_in_a_built_section() {
        let ids: HashSet<_> = ROWS.iter().map(|row| row.id).collect();
        assert_eq!(ids.len(), ROWS.len());
        assert!(ROWS.iter().all(|row| row.section.is_built()));
    }

    #[test]
    fn every_built_section_has_rows() {
        for section in Section::built() {
            assert!(!of(section).is_empty(), "{section:?}");
        }
    }

    #[test]
    fn a_section_shows_its_groups_in_order() {
        let headings: Vec<_> = of(Section::General)
            .iter()
            .map(|block| block.heading)
            .collect();
        assert_eq!(headings, [APP, EDITOR, COMMAND_LINE]);
    }

    #[test]
    fn a_search_looks_at_the_name_the_text_and_more_words() {
        assert_eq!(names(&matching("inlay HINTS")), ["Inlay hints"]);
        assert_eq!(names(&matching("hotkey")), ["Open tako from any app"]);
        assert_eq!(names(&matching("dark")), ["Appearance", "Syntax theme"]);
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
