use std::path::PathBuf;

use gpui::{
    Action, Anchor, AnyElement, Context, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Pixels, Point, StatefulInteractiveElement, Window,
    anchored, deferred, px,
};
use gpui_component::input::{Copy, Cut, Paste};
use tako_protocol::repo_or_folder::RepoOrFolder;

use crate::actions::{
    FindUses, Format, GoToDeclaration, GoToDefinition, GoToImplementations, GoToTypeDefinition,
    NextProblem, OrganizeImports, PreviousProblem, Rename, SearchSymbols, SearchText, ShowCalls,
    ShowCompletion, ShowProblems, ShowQuickFixes, ShowSignature, ShowSymbols, UndoRename,
};
use crate::editor::labels;
use crate::editor::open_files::{FileKey, OpenFile};
use crate::editor::view::EditorView;
use crate::labels::symbol_search::symbols_in;
use crate::labels::text_search::TEXT_SEARCH;
use crate::parts::menu::{MenuRow, MenuSwitch, menu_box, menu_line, menu_row, menu_switch};

const WIDTH: f32 = 280.;
const WINDOW_MARGIN: f32 = 8.;
const PRIORITY: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewTerminalHere {
    pub file: FileKey,
    pub folder: PathBuf,
}

pub struct OpenMenu {
    own: RepoOrFolder,
    position: Point<Pixels>,
    focus: FocusHandle,
    has_selection: bool,
    is_read_only: bool,
    is_rust: bool,
    a_server_answers: bool,
    has_symbols: bool,
    lists_problems: bool,
    completion_is_off: bool,
    can_undo_a_rename: bool,
    new_terminal: Option<NewTerminalHere>,
}

struct Row {
    shown: MenuRow,
    action: fn() -> Box<dyn Action>,
}

impl Row {
    fn render(self, cx: &Context<EditorView>) -> impl IntoElement + use<> {
        let (is_on, action) = (self.shown.is_on, self.action);
        menu_row(self.shown, cx).on_click(cx.listener(move |view, _, window, cx| {
            if is_on {
                view.run_from_the_menu(action(), window, cx);
            }
        }))
    }
}

impl OpenMenu {
    fn text_rows(&self) -> [Row; 3] {
        let can_edit = !self.is_read_only;
        let row = |id, label, keys, is_on, action| Row {
            shown: MenuRow {
                id,
                label,
                keys,
                is_on,
            },
            action,
        };
        [
            row(
                "editor-cut",
                labels::CUT,
                "⌘X",
                can_edit && self.has_selection,
                || Box::new(Cut),
            ),
            row(
                "editor-copy",
                labels::COPY,
                "⌘C",
                self.has_selection,
                || Box::new(Copy),
            ),
            row("editor-paste", labels::PASTE, "⌘V", can_edit, || {
                Box::new(Paste)
            }),
        ]
    }

    fn place_rows(&self) -> Vec<Row> {
        let row = |id, label, keys, action| Row {
            shown: MenuRow {
                id,
                label,
                keys,
                is_on: self.a_server_answers,
            },
            action,
        };
        let declaration = self.is_rust.then(|| {
            row(
                "editor-go-to-declaration",
                labels::GO_TO_DECLARATION,
                "",
                || Box::new(GoToDeclaration),
            )
        });
        let definition = row(
            "editor-go-to-definition",
            labels::GO_TO_DEFINITION,
            "F12",
            || Box::new(GoToDefinition),
        );
        let the_rest = [
            row(
                "editor-go-to-type-definition",
                labels::GO_TO_TYPE_DEFINITION,
                "",
                || Box::new(GoToTypeDefinition),
            ),
            row(
                "editor-go-to-implementations",
                labels::GO_TO_IMPLEMENTATIONS,
                "",
                || Box::new(GoToImplementations),
            ),
            row("editor-find-uses", labels::FIND_USES, "⇧F12", || {
                Box::new(FindUses)
            }),
            row("editor-calls", labels::CALLS, "", || Box::new(ShowCalls)),
        ];
        let first = [definition].into_iter().chain(declaration);
        first.chain(the_rest).collect()
    }

    fn search_rows(&self) -> [Row; 3] {
        let in_the_file = Row {
            shown: MenuRow {
                id: "editor-symbols",
                label: labels::SYMBOLS_IN_THE_FILE,
                keys: "⇧⌘O",
                is_on: self.has_symbols,
            },
            action: || Box::new(ShowSymbols),
        };
        let in_the_repo = Row {
            shown: MenuRow {
                id: "editor-repo-symbols",
                label: symbols_in(self.own),
                keys: "⌘T",
                is_on: self.a_server_answers,
            },
            action: || Box::new(SearchSymbols),
        };
        let text = Row {
            shown: MenuRow {
                id: "editor-text-search",
                label: TEXT_SEARCH,
                keys: "⇧⌘F",
                is_on: true,
            },
            action: || Box::new(SearchText),
        };
        [in_the_file, in_the_repo, text]
    }

    fn problem_rows(&self) -> [Row; 3] {
        let row = |id, label, keys, action| Row {
            shown: MenuRow {
                id,
                label,
                keys,
                is_on: self.lists_problems,
            },
            action,
        };
        [
            row("editor-problems", labels::PROBLEMS_LIST, "⇧⌘M", || {
                Box::new(ShowProblems)
            }),
            row("editor-next-problem", labels::NEXT_PROBLEM, "F8", || {
                Box::new(NextProblem)
            }),
            row(
                "editor-previous-problem",
                labels::PREVIOUS_PROBLEM,
                "⇧F8",
                || Box::new(PreviousProblem),
            ),
        ]
    }

    fn typing_rows(&self) -> [Row; 3] {
        let row = |id, label, keys, is_on, action| Row {
            shown: MenuRow {
                id,
                label,
                keys,
                is_on,
            },
            action,
        };
        [
            row(
                "editor-completion",
                labels::COMPLETION,
                "⌃Space",
                self.a_server_answers && !self.completion_is_off,
                || Box::new(ShowCompletion),
            ),
            row(
                "editor-signature",
                labels::SIGNATURE_HELP,
                "⇧⌘Space",
                self.a_server_answers,
                || Box::new(ShowSignature),
            ),
            row(
                "editor-quick-fixes",
                labels::QUICK_FIXES,
                "⌘.",
                self.a_server_answers,
                || Box::new(ShowQuickFixes),
            ),
        ]
    }

    fn edit_rows(&self, has_another_formatter: bool) -> Vec<Row> {
        let row = |id, label, keys, action| Row {
            shown: MenuRow {
                id,
                label,
                keys,
                is_on: self.a_server_answers,
            },
            action,
        };
        let format = (!has_another_formatter).then(|| {
            row("editor-format", labels::FORMAT, "⇧⌥F", || {
                Box::new(Format)
            })
        });
        let organize = (!self.is_rust).then(|| {
            row(
                "editor-organize-imports",
                labels::ORGANIZE_IMPORTS,
                "",
                || Box::new(OrganizeImports),
            )
        });
        let rename = row("editor-rename", labels::RENAME, "F2", || Box::new(Rename));
        let undo_rename = Row {
            shown: MenuRow {
                id: "editor-undo-rename",
                label: labels::UNDO_RENAME,
                keys: "",
                is_on: self.can_undo_a_rename,
            },
            action: || Box::new(UndoRename),
        };
        let renames = [rename, undo_rename].into_iter();
        renames.chain(format).chain(organize).collect()
    }

    fn hints_row(&self, shows_hints: bool, cx: &Context<EditorView>) -> impl IntoElement {
        let is_on = self.a_server_answers;
        let row = MenuSwitch {
            id: "editor-inlay-hints",
            label: labels::INLAY_HINTS,
            is_on,
            is_checked: shows_hints,
        };
        menu_switch(row, cx).on_click(cx.listener(move |view, _, _, cx| {
            if is_on {
                view.switch_the_inlay_hints(cx);
            }
        }))
    }

    fn render(
        &self,
        has_another_formatter: bool,
        shows_hints: bool,
        cx: &Context<EditorView>,
    ) -> AnyElement {
        let edits = self.edit_rows(has_another_formatter);
        let menu = menu_box("editor-menu", WIDTH, cx)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|view, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    view.close_menu(window, cx);
                }
            }))
            .on_mouse_down_out(cx.listener(|view, _, window, cx| view.close_menu(window, cx)))
            .children(self.text_rows().map(|row| row.render(cx)))
            .child(menu_line(cx))
            .children(self.place_rows().into_iter().map(|row| row.render(cx)))
            .child(menu_line(cx))
            .children(self.search_rows().map(|row| row.render(cx)))
            .child(menu_line(cx))
            .children(self.problem_rows().map(|row| row.render(cx)))
            .child(menu_line(cx))
            .children(self.typing_rows().map(|row| row.render(cx)))
            .child(menu_line(cx))
            .children(edits.into_iter().map(|row| row.render(cx)))
            .child(menu_line(cx))
            .child(self.hints_row(shows_hints, cx))
            .child(menu_line(cx))
            .child(self.new_terminal_row(cx));
        deferred(
            anchored()
                .position(self.position)
                .anchor(Anchor::TopLeft)
                .snap_to_window_with_margin(px(WINDOW_MARGIN))
                .child(menu),
        )
        .with_priority(PRIORITY)
        .into_any_element()
    }

    fn new_terminal_row(&self, cx: &Context<EditorView>) -> impl IntoElement {
        let new_terminal = self.new_terminal.clone();
        let row = MenuRow {
            id: "editor-new-terminal",
            label: labels::NEW_TERMINAL_HERE,
            keys: "",
            is_on: new_terminal.is_some(),
        };
        menu_row(row, cx).on_click(cx.listener(move |view, _, window, cx| {
            if let Some(new_terminal) = new_terminal.clone() {
                view.close_menu(window, cx);
                cx.emit(new_terminal);
            }
        }))
    }
}

impl EventEmitter<NewTerminalHere> for EditorView {}

impl EditorView {
    pub(super) fn render_menu(&self, cx: &Context<EditorView>) -> Option<AnyElement> {
        let formatter = self.shown_file().and_then(|file| file.another_formatter);
        let menu = self.menu.as_ref()?;
        Some(menu.render(formatter.is_some(), self.shows_inlay_hints(cx), cx))
    }

    pub(super) fn open_a_terminal_here(&self, cx: &mut Context<EditorView>) {
        if let Some(new_terminal) = self.shown_file().and_then(new_terminal_for) {
            cx.emit(new_terminal);
        }
    }

    pub(super) fn open_menu(&mut self, window: &mut Window, cx: &mut Context<EditorView>) {
        let Some(file) = self.shown_file() else {
            return;
        };
        let is_read_only = file.is_read_only();
        let key = file.key.clone();
        let is_rust = file.language.is_rust();
        let has_symbols = file.has_symbols();
        let new_terminal = new_terminal_for(file);
        let has_selection = !file.text.read(cx).selected_range().is_empty();
        self.look_for_another_formatter(&key, cx).detach();
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        self.menu = Some(OpenMenu {
            own: self.shown_repo_or_folder(),
            position: window.mouse_position(),
            focus,
            has_selection,
            is_read_only,
            is_rust,
            a_server_answers: self.a_server_answers(cx),
            has_symbols,
            lists_problems: self.lists_problems(cx),
            completion_is_off: self.completion_is_off(cx),
            can_undo_a_rename: self.can_undo_a_rename(),
            new_terminal,
        });
        cx.notify();
    }

    #[cfg(test)]
    pub fn searches_in_the_menu(&self) -> Vec<&'static str> {
        let searches = self.menu.iter().flat_map(OpenMenu::search_rows);
        searches.map(|row| row.shown.label).collect()
    }

    fn close_menu(&mut self, window: &mut Window, cx: &mut Context<EditorView>) {
        if self.menu.take().is_some() {
            self.focus_the_text(window, cx);
            cx.notify();
        }
    }

    fn run_from_the_menu(
        &mut self,
        action: Box<dyn Action>,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        self.close_menu(window, cx);
        if let Some(file) = self.shown_file() {
            let text = file.text.focus_handle(cx);
            window.defer(cx, move |window, cx| {
                text.dispatch_action(action.as_ref(), window, cx)
            });
        }
    }
}

fn new_terminal_for(file: &OpenFile) -> Option<NewTerminalHere> {
    let place = file.disk.place.as_ref()?;
    Some(NewTerminalHere {
        file: file.key.clone(),
        folder: place.folder.path.clone(),
    })
}
