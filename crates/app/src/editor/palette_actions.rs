use gpui::{App, Context, Window};
use gpui_kit_assets::IconName;

use crate::actions::{
    FindUses, GoToDeclaration, GoToDefinition, GoToImplementations, GoToTypeDefinition,
};
use crate::editor::labels;
use crate::editor::language_server::go_to::Wanted;
use crate::editor::view::EditorView;
use crate::palette::registry::{OpenCode, PaletteAction, When};

pub const PALETTE_ACTIONS: &[PaletteAction] = &[
    PaletteAction {
        name: labels::GO_TO_DEFINITION,
        keywords: &["jump"],
        icon: IconName::ArrowRight,
        when: When::OnCode,
        action: || Box::new(GoToDefinition),
    },
    PaletteAction {
        name: labels::GO_TO_DECLARATION,
        keywords: &["jump"],
        icon: IconName::ArrowRight,
        when: When::OnRustCode,
        action: || Box::new(GoToDeclaration),
    },
    PaletteAction {
        name: labels::GO_TO_TYPE_DEFINITION,
        keywords: &["jump"],
        icon: IconName::ArrowRight,
        when: When::OnCode,
        action: || Box::new(GoToTypeDefinition),
    },
    PaletteAction {
        name: labels::GO_TO_IMPLEMENTATIONS,
        keywords: &["jump"],
        icon: IconName::ArrowRight,
        when: When::OnCode,
        action: || Box::new(GoToImplementations),
    },
    PaletteAction {
        name: labels::FIND_USES,
        keywords: &["references", "usages"],
        icon: IconName::Search,
        when: When::OnCode,
        action: || Box::new(FindUses),
    },
];

impl EditorView {
    pub fn open_code(&self, cx: &App) -> Option<OpenCode> {
        self.shown_file().map(|file| OpenCode {
            is_rust: file.language.is_rust(),
            a_server_answers: self.a_server_answers(cx),
        })
    }

    pub fn go_to_from_the_palette(
        &mut self,
        wanted: Wanted,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        self.come_to_the_front(window, cx);
        self.go_to_from_here(wanted, window, cx);
    }
}
