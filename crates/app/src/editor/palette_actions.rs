use gpui::{Action, App, Context, Window};
use gpui_kit_assets::IconName;

use crate::actions::{
    FindUses, Fold, Format, GoToDeclaration, GoToDefinition, GoToImplementations,
    GoToTypeDefinition, NextProblem, OrganizeImports, PreviousProblem, Rename, ShowCalls,
    ShowCompletion, ShowProblems, ShowQuickFixes, ShowSignature, ShowSymbols, SwitchInlayHints,
    UndoRename, Unfold,
};
use crate::editor::labels;
use crate::editor::language_server::go_to::wanted_by;
use crate::editor::language_server::problems::Neighbor;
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
    PaletteAction {
        name: labels::CALLS,
        keywords: &["callers", "callees", "call hierarchy"],
        icon: IconName::ListTree,
        when: When::OnCode,
        action: || Box::new(ShowCalls),
    },
    PaletteAction {
        name: labels::SYMBOLS_IN_THE_FILE,
        keywords: &["outline"],
        icon: IconName::ListTree,
        when: When::InAFileWithSymbols,
        action: || Box::new(ShowSymbols),
    },
    PaletteAction {
        name: labels::PROBLEMS_LIST,
        keywords: &["errors", "warnings", "diagnostics"],
        icon: IconName::TriangleAlert,
        when: When::WhereProblemsShow,
        action: || Box::new(ShowProblems),
    },
    PaletteAction {
        name: labels::NEXT_PROBLEM,
        keywords: &["error", "warning"],
        icon: IconName::ArrowDown,
        when: When::WhereProblemsShow,
        action: || Box::new(NextProblem),
    },
    PaletteAction {
        name: labels::PREVIOUS_PROBLEM,
        keywords: &["error", "warning"],
        icon: IconName::ArrowUp,
        when: When::WhereProblemsShow,
        action: || Box::new(PreviousProblem),
    },
    PaletteAction {
        name: labels::COMPLETION,
        keywords: &["autocomplete", "suggest", "names"],
        icon: IconName::TextCursorInput,
        when: When::WhereNamesComplete,
        action: || Box::new(ShowCompletion),
    },
    PaletteAction {
        name: labels::SIGNATURE_HELP,
        keywords: &["parameters", "arguments"],
        icon: IconName::Parentheses,
        when: When::OnCode,
        action: || Box::new(ShowSignature),
    },
    PaletteAction {
        name: labels::QUICK_FIXES,
        keywords: &["code actions"],
        icon: IconName::ArrowRight,
        when: When::OnCode,
        action: || Box::new(ShowQuickFixes),
    },
    PaletteAction {
        name: labels::RENAME,
        keywords: &["refactor"],
        icon: IconName::TextCursorInput,
        when: When::OnCode,
        action: || Box::new(Rename),
    },
    PaletteAction {
        name: labels::UNDO_RENAME,
        keywords: &["refactor", "take back"],
        icon: IconName::ArrowLeft,
        when: When::AfterARename,
        action: || Box::new(UndoRename),
    },
    PaletteAction {
        name: labels::FORMAT,
        keywords: &["rustfmt"],
        icon: IconName::ArrowRight,
        when: When::WhereFormatFits,
        action: || Box::new(Format),
    },
    PaletteAction {
        name: labels::ORGANIZE_IMPORTS,
        keywords: &["sort"],
        icon: IconName::ArrowRight,
        when: When::InATypescriptFile,
        action: || Box::new(OrganizeImports),
    },
    PaletteAction {
        name: labels::INLAY_HINTS,
        keywords: &["types", "parameter names"],
        icon: IconName::TextCursorInput,
        when: When::OnCode,
        action: || Box::new(SwitchInlayHints),
    },
    PaletteAction {
        name: labels::FOLD,
        keywords: &["collapse"],
        icon: IconName::FoldVertical,
        when: When::OnABlockToFold,
        action: || Box::new(Fold),
    },
    PaletteAction {
        name: labels::UNFOLD,
        keywords: &["expand"],
        icon: IconName::UnfoldVertical,
        when: When::OnAFoldedBlock,
        action: || Box::new(Unfold),
    },
];

pub fn is_for_the_editor(action: &dyn Action) -> bool {
    let mut listed = PALETTE_ACTIONS.iter();
    listed.any(|entry| (entry.action)().partial_eq(action))
}

impl EditorView {
    pub fn open_code(&self, cx: &App) -> Option<OpenCode> {
        let file = self.shown_file();
        let file = file.filter(|_| self.shown_preview().is_none());
        file.map(|file| OpenCode {
            is_rust: file.language.is_rust(),
            a_server_answers: self.a_server_answers(cx),
            has_symbols: file.has_symbols(),
            can_fold: self.can_fold(cx),
            can_unfold: self.can_unfold(cx),
            lists_problems: self.lists_problems(cx),
            completion_is_off: self.completion_is_off(cx),
            another_formatter: file.another_formatter,
            can_undo_a_rename: self.can_undo_a_rename(),
        })
    }

    pub fn run_from_the_palette(
        &mut self,
        action: &dyn Action,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        self.come_to_the_front(window, cx);
        if let Some(wanted) = wanted_by(action) {
            self.go_to_from_here(wanted, window, cx);
        } else if action.partial_eq(&ShowCalls) {
            self.show_the_calls(window, cx);
        } else if action.partial_eq(&ShowSymbols) {
            self.open_the_tree(window, cx);
        } else if action.partial_eq(&ShowProblems) {
            self.open_the_problems(window, cx);
        } else if action.partial_eq(&NextProblem) {
            self.step_to_a_problem(Neighbor::Next, window, cx);
        } else if action.partial_eq(&PreviousProblem) {
            self.step_to_a_problem(Neighbor::Previous, window, cx);
        } else if action.partial_eq(&ShowCompletion) {
            self.show_completion(cx);
        } else if action.partial_eq(&ShowSignature) {
            self.show_signature(cx);
        } else if action.partial_eq(&ShowQuickFixes) {
            self.show_fixes(cx);
        } else if action.partial_eq(&Rename) {
            self.rename(window, cx);
        } else if action.partial_eq(&UndoRename) {
            self.undo_the_rename(window, cx);
        } else if action.partial_eq(&Format) {
            self.format_the_file(window, cx);
        } else if action.partial_eq(&OrganizeImports) {
            self.organize_the_imports(window, cx);
        } else if action.partial_eq(&SwitchInlayHints) {
            self.switch_the_inlay_hints(cx);
        } else if action.partial_eq(&Fold) {
            self.fold_here(window, cx);
        } else if action.partial_eq(&Unfold) {
            self.unfold_here(cx);
        }
    }
}
