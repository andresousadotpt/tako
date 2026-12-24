use std::time::Duration;

use gpui::{App, Context, ScrollHandle, Task, Window};
use gpui_component::input::Enter;
use tako_protocol::language_server::{Fix, FixKind, Language, LanguageServerFixesParams};

use super::asking::{Asked, Wanted};
use super::fixes_view::place_in_the_menu;
use super::{NotMade, labels};
use crate::editor::language_server::reason::{AskedFor, Reason, WhyNot};
use crate::editor::open_files::FileKey;
use crate::editor::view::EditorView;

const WAIT_BEFORE_IT_SAYS_SO: Duration = Duration::from_millis(200);

pub struct FixMenu {
    pub(super) file: FileKey,
    pub(super) caret: usize,
    pub(super) shows: Shows,
    pub(super) scroll: ScrollHandle,
    _asking: Task<()>,
    _says_that_it_waits: Task<()>,
}

pub(super) enum Shows {
    Nothing,
    ThatItWaits,
    Fixes { fixes: Vec<Fix>, picked: usize },
}

impl EditorView {
    pub(in crate::editor) fn show_fixes(&mut self, cx: &mut Context<EditorView>) {
        if self.compares_the_shown_file() {
            return;
        }
        let Some(file) = self.shown_file() else {
            return;
        };
        let (key, caret) = (file.key.clone(), file.text.read(cx).cursor());
        let Some(span) = self.selected_span(cx) else {
            return;
        };
        self.close_hover_card(cx);
        self.close_the_names(cx);
        self.close_the_problem_card(cx);
        self.language.reason = None;
        self.language.edits.menu = None;
        if !self.a_server_can_answer(cx) {
            return self.say_why_not(WhyNot::NoServerAnswers, AskedFor::Fixes, caret, cx);
        }
        let path = key.path.clone();
        let asking = self.ask_about_the_text(
            &key.path,
            move |version, connection, cx| {
                let params = LanguageServerFixesParams {
                    path,
                    version,
                    span,
                };
                connection.find_fixes(params, cx)
            },
            cx,
        );
        let asking = cx.spawn(async move |view, cx| {
            let found = match asking {
                Some(asking) => asking.await,
                None => None,
            };
            let found = found.filter(|(version, found)| found.version == *version);
            let fixes = found.map(|(_, found)| found.fixes);
            view.update(cx, |view, cx| view.found_fixes(fixes, cx)).ok();
        });
        let says_that_it_waits = cx.spawn(async move |view, cx| {
            cx.background_executor().timer(WAIT_BEFORE_IT_SAYS_SO).await;
            view.update(cx, |view, cx| view.say_that_it_finds_fixes(cx))
                .ok();
        });
        self.language.edits.menu = Some(FixMenu {
            file: key,
            caret,
            shows: Shows::Nothing,
            scroll: ScrollHandle::new(),
            _asking: asking,
            _says_that_it_waits: says_that_it_waits,
        });
        cx.notify();
    }

    pub fn say_that_it_finds_fixes(&mut self, cx: &mut Context<EditorView>) {
        if let Some(menu) = &mut self.language.edits.menu
            && matches!(menu.shows, Shows::Nothing)
        {
            menu.shows = Shows::ThatItWaits;
            cx.notify();
        }
    }

    fn found_fixes(&mut self, fixes: Option<Vec<Fix>>, cx: &mut Context<EditorView>) {
        let Some(menu) = &mut self.language.edits.menu else {
            return;
        };
        let caret = menu.caret;
        match fixes {
            Some(mut fixes) if !fixes.is_empty() => {
                fixes.sort_by_key(|fix| fix.kind == FixKind::Refactoring);
                menu.shows = Shows::Fixes { fixes, picked: 0 };
            }
            Some(_) => {
                self.language.edits.menu = None;
                let none = Reason::new(labels::NO_FIXES_HERE, AskedFor::Fixes)
                    .because(self.why_no_refactorings(cx));
                self.show_the_reason(none, caret, cx);
            }
            None => {
                self.language.edits.menu = None;
                self.say_why_not(WhyNot::NoAnswer, AskedFor::Fixes, caret, cx);
            }
        }
        cx.notify();
    }

    fn why_no_refactorings(&self, cx: &App) -> Option<String> {
        let file = self.shown_file()?;
        let is_typescript = Language::of(&file.key.path) == Some(Language::Typescript);
        let has_selection = !file.text.read(cx).selected_range().is_empty();
        (is_typescript && has_selection).then(|| labels::TYPESCRIPT_HAS_NO_REFACTORINGS.to_string())
    }

    pub(in crate::editor) fn move_in_the_fixes(&mut self, by: isize, cx: &mut Context<EditorView>) {
        let Some(menu) = &mut self.language.edits.menu else {
            return;
        };
        let Shows::Fixes { fixes, picked } = &mut menu.shows else {
            return;
        };
        *picked = (*picked as isize + by).rem_euclid(fixes.len() as isize) as usize;
        menu.scroll
            .scroll_to_item(place_in_the_menu(fixes, *picked));
        cx.stop_propagation();
        cx.notify();
    }

    pub(in crate::editor) fn enter_takes_a_fix(
        &mut self,
        enter: &Enter,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        let menu = self.language.edits.menu.as_ref();
        if let Some(Shows::Fixes { picked, .. }) = menu.map(|menu| &menu.shows)
            && Enter::is_primary(enter)
        {
            self.take_the_fix(*picked, window, cx);
            cx.stop_propagation();
        }
    }

    pub(in crate::editor) fn escape_closes_the_fixes(&mut self, cx: &mut Context<EditorView>) {
        if self.close_the_fixes(cx) {
            cx.stop_propagation();
        }
    }

    pub(in crate::editor::language_server) fn close_the_fixes(
        &mut self,
        cx: &mut Context<EditorView>,
    ) -> bool {
        let menu = self.language.edits.menu.take();
        if menu.is_some() {
            cx.notify();
        }
        menu.is_some_and(|menu| !matches!(menu.shows, Shows::Nothing))
    }

    pub(super) fn take_the_fix(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        let Some(menu) = self.language.edits.menu.take() else {
            return;
        };
        cx.notify();
        let Shows::Fixes { fixes, .. } = &menu.shows else {
            return;
        };
        let Some(fix) = fixes.get(index).cloned() else {
            return;
        };
        let asked = Asked {
            file: menu.file,
            wanted: Wanted::Fix(fix),
        };
        self.make_and_show_a_set(asked, window, cx);
    }

    pub(super) fn say_why_the_fix_didnt_apply(
        &mut self,
        why: NotMade,
        cx: &mut Context<EditorView>,
    ) {
        let caret = self
            .shown_file()
            .map(|file| file.text.read(cx).cursor())
            .unwrap_or_default();
        let detail = match why {
            NotMade::NoAnswer => {
                return self.say_why_not(WhyNot::NoAnswer, AskedFor::Fixes, caret, cx);
            }
            NotMade::TheTextChanged => Some(labels::CHANGED_WHILE_THE_FIX_WAS_MADE.to_string()),
            NotMade::HasUnsavedText(path) => Some(labels::save_it_first(&path)),
            NotMade::Refused(why) => why,
        };
        let reason = Reason::new(labels::DIDNT_APPLY_THE_FIX, AskedFor::Fixes).because(detail);
        self.show_the_reason(reason, caret, cx);
    }

    #[cfg(test)]
    pub fn fixes_text(&self) -> Option<Vec<String>> {
        let menu = self.language.edits.menu.as_ref()?;
        match &menu.shows {
            Shows::Nothing => None,
            Shows::ThatItWaits => Some(vec![labels::FINDING_FIXES.to_string()]),
            Shows::Fixes { fixes, picked } => {
                let rows = fixes.iter().enumerate().map(|(index, fix)| {
                    let mark = if index == *picked { "> " } else { "" };
                    format!("{mark}{}", fix.title)
                });
                Some(rows.collect())
            }
        }
    }
}
