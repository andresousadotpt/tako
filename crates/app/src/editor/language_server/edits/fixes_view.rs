use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, Role, SharedString,
    StatefulInteractiveElement, Window,
};

use super::fixes::{FixMenu, Shows};
use super::labels;
use crate::editor::language_server::at_the_line::{Side, at_the_line};
use crate::editor::view::EditorView;
use crate::parts::fix_menu::{FixGroup, fix_menu, fix_row, height_of};
use crate::parts::reason_card::reason_card;
use tako_protocol::language_server::{Fix, FixKind};

impl EditorView {
    pub(in crate::editor::language_server) fn render_fixes(
        &self,
        window: &Window,
        cx: &Context<EditorView>,
    ) -> Option<AnyElement> {
        let menu = self.language.edits.menu.as_ref()?;
        let file = self.shown_file().filter(|file| file.key == menu.file)?;
        let line = file
            .text
            .read(cx)
            .range_to_bounds(&(menu.caret..menu.caret))?;
        let window_height = window.viewport_size().height;
        let side_for = |height| {
            let room = |side: Side| side.room(line, window_height);
            if height <= room(Side::Below) || room(Side::Below) >= room(Side::Above) {
                Side::Below
            } else {
                Side::Above
            }
        };
        match &menu.shows {
            Shows::Nothing => None,
            Shows::ThatItWaits => {
                let card = reason_card(labels::FINDING_FIXES.into(), None, cx)
                    .debug_selector(|| "finding-fixes".to_string())
                    .occlude();
                Some(at_the_line(line, Side::Below, card))
            }
            Shows::Fixes { fixes, picked } => {
                let side = side_for(height_of(kinds_in(fixes).count(), fixes.len()));
                let card =
                    self.menu_of_fixes(menu, fixes, *picked, side.room(line, window_height), cx);
                Some(at_the_line(line, side, card))
            }
        }
    }

    fn menu_of_fixes(
        &self,
        menu: &FixMenu,
        fixes: &[Fix],
        picked: usize,
        room: gpui::Pixels,
        cx: &Context<EditorView>,
    ) -> impl IntoElement + use<> {
        let row = |(index, fix): (usize, &Fix)| {
            let title = SharedString::from(fix.title.clone());
            fix_row(index, title.clone(), index == picked, cx)
                .debug_selector(move || format!("fix-{index}"))
                .role(Role::MenuItem)
                .aria_label(title)
                .on_click(cx.listener(move |view, _, window, cx| {
                    view.take_the_fix(index, window, cx);
                }))
                .into_any_element()
        };
        let groups = kinds_in(fixes).map(|kind| {
            let fixes = fixes.iter().enumerate();
            FixGroup {
                heading: labels::heading_of(kind),
                rows: fixes.filter(|(_, fix)| fix.kind == kind).map(row).collect(),
            }
        });
        fix_menu(groups.collect(), &menu.scroll, room, cx)
            .debug_selector(|| "fix-menu".to_string())
            .occlude()
            .on_mouse_down_out(cx.listener(|view, _, _, cx| {
                view.close_the_fixes(cx);
            }))
    }
}

pub(super) fn kinds_in(fixes: &[Fix]) -> impl Iterator<Item = FixKind> {
    let kinds = [FixKind::QuickFix, FixKind::Refactoring].into_iter();
    kinds.filter(|kind| fixes.iter().any(|fix| fix.kind == *kind))
}

pub(super) fn place_in_the_menu(fixes: &[Fix], picked: usize) -> usize {
    let is_quick_fix = |fix: &&Fix| fix.kind == FixKind::QuickFix;
    let quick_fixes = fixes.iter().filter(is_quick_fix).count();
    let is_in_the_second_group = quick_fixes > 0 && picked >= quick_fixes;
    let headings_and_lines = if is_in_the_second_group { 3 } else { 1 };
    picked + headings_and_lines
}
