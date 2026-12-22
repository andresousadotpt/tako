use std::path::{Path, PathBuf};

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, AppContext, BoxShadow, Context, Div, Entity, EventEmitter, FocusHandle,
    Focusable, Hsla, InteractiveElement, IntoElement, ParentElement, Pixels, Render, Role,
    ScrollHandle, SharedString, Stateful, StatefulInteractiveElement, Styled, Subscription, Window,
    actions, div, point, px,
};
use gpui_component::input::{Input, InputEvent, InputState};
use tako_protocol::storage::{ListedRepo, RepoId};

use crate::labels;
use crate::palette::rows::{self, Pick, Row};
use crate::parts::button::shortcut_hint;
use crate::parts::repo_badge::{BadgeSize, repo_badge};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

actions!(
    folder_menu,
    [SelectPrevious, SelectNext, PickRow, CloseMenu]
);

const WIDTH: Pixels = px(340.);
const LIST_ROOM: Pixels = px(254.);
const NO_MARK_WIDTH: Pixels = px(1.);
const CHECK: &str = "✓";
const KEY_CONTEXT: &str = "FolderMenu";
pub const FIELD_CONTEXT: Option<&str> = Some("FolderMenu > Input");

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderMenuEvent {
    Picked(PathBuf),
    ChooseAnother,
    Closed,
}

impl EventEmitter<FolderMenuEvent> for FolderMenu {}

pub struct FolderMenu {
    field: Entity<InputState>,
    repos: Vec<ListedRepo>,
    in_use: Vec<PathBuf>,
    selected: usize,
    scroll: ScrollHandle,
    _changes: Subscription,
}

impl FolderMenu {
    pub fn new(
        repos: &[ListedRepo],
        in_use: &[PathBuf],
        window: &mut Window,
        cx: &mut Context<FolderMenu>,
    ) -> FolderMenu {
        let field = cx.new(|cx| InputState::new(window, cx).placeholder(labels::FIND_A_FOLDER));
        let changes = cx.subscribe(&field, |menu, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                menu.select(0, cx);
            }
        });
        let repos = with_folders_in_use(repos, in_use);
        let selected = rows::folder_rows("", &repos, None)
            .iter()
            .position(|row| in_use.first().map(PathBuf::as_path) == folder_of(row))
            .unwrap_or_default();
        FolderMenu {
            field,
            repos,
            in_use: in_use.to_vec(),
            selected,
            scroll: ScrollHandle::new(),
            _changes: changes,
        }
    }

    fn rows(&self, cx: &App) -> Vec<Row> {
        rows::folder_rows(&self.field.read(cx).value(), &self.repos, None)
    }

    fn is_checked(&self, folder: &Path) -> bool {
        matches!(self.in_use.as_slice(), [only] if only == folder)
    }

    fn select(&mut self, index: usize, cx: &mut Context<FolderMenu>) {
        if self.selected != index {
            self.selected = index;
            cx.notify();
        }
    }

    fn move_selection(&mut self, step: isize, cx: &mut Context<FolderMenu>) {
        let choose_another = self.rows(cx).len();
        let count = choose_another as isize + 1;
        let next = (self.selected as isize + step).rem_euclid(count) as usize;
        self.select(next, cx);
        if next < choose_another {
            self.scroll.scroll_to_item(next);
        }
    }

    fn pick_selected(&self, cx: &mut Context<FolderMenu>) {
        cx.emit(match self.rows(cx).get(self.selected).and_then(folder_of) {
            Some(folder) => FolderMenuEvent::Picked(folder.to_path_buf()),
            None => FolderMenuEvent::ChooseAnother,
        });
    }

    fn line(&self, index: usize, id: SharedString, cx: &Context<FolderMenu>) -> Stateful<Div> {
        let selector = id.to_string();
        let selected = self.selected == index;
        div()
            .id(id)
            .debug_selector(move || selector)
            .role(Role::ListBoxOption)
            .aria_selected(selected)
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .h(px(30.))
            .px_2()
            .rounded(px(6.))
            .text_role(TextRole::Body, cx)
            .cursor_pointer()
            .when(selected, |line| line.bg(hsla(cx.palette().fill)))
            .on_mouse_move(cx.listener(move |menu, _, _, cx| menu.select(index, cx)))
            .on_click(cx.listener(move |menu, _, _, cx| {
                menu.select(index, cx);
                menu.pick_selected(cx);
            }))
    }

    fn folder_line(&self, index: usize, row: &Row, cx: &Context<FolderMenu>) -> Option<AnyElement> {
        let folder = folder_of(row)?;
        let palette = cx.palette();
        let checked = self.is_checked(folder);
        let name_role = if checked {
            TextRole::Label
        } else {
            TextRole::Body
        };
        let path = folder.display().to_string();
        let line = self
            .line(index, folder_line_id(folder).into(), cx)
            .aria_label(row.title.clone())
            .child(if checked {
                div()
                    .debug_selector(|| "folder-in-use".to_string())
                    .flex_none()
                    .text_role(TextRole::Button, cx)
                    .text_color(hsla(palette.tako_blue_text))
                    .child(CHECK)
            } else {
                div().flex_none().w(NO_MARK_WIDTH)
            })
            .child(repo_badge(&path, BadgeSize::Large, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_role(name_role, cx)
                    .text_color(hsla(palette.text))
                    .child(row.title.clone()),
            );
        Some(line.into_any_element())
    }

    fn list(&self, rows: &[Row], cx: &Context<FolderMenu>) -> impl IntoElement {
        let lines = rows
            .iter()
            .enumerate()
            .filter_map(|(index, row)| self.folder_line(index, row, cx));
        div()
            .id("folder-list")
            .role(Role::ListBox)
            .flex()
            .flex_col()
            .gap(px(2.))
            .max_h(LIST_ROOM)
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .children(lines)
    }

    fn no_match(&self, cx: &Context<FolderMenu>) -> impl IntoElement {
        let query = self.field.read(cx).value();
        div()
            .debug_selector(|| "no-folder-matches".to_string())
            .px_2()
            .py(px(7.))
            .truncate()
            .text_role(TextRole::Body, cx)
            .text_color(hsla(cx.palette().muted))
            .child(labels::no_folder_matches(query.trim()))
    }

    fn choose_another(&self, index: usize, cx: &Context<FolderMenu>) -> impl IntoElement {
        self.line(index, "choose-another-folder".into(), cx)
            .text_color(hsla(cx.palette().text_soft))
            .child(div().flex_1().child(labels::CHOOSE_ANOTHER_FOLDER))
            .child(shortcut_hint(labels::CHOOSE_ANOTHER_FOLDER_KEYS, cx))
    }
}

impl Focusable for FolderMenu {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.field.focus_handle(cx)
    }
}

impl Render for FolderMenu {
    fn render(&mut self, _: &mut Window, cx: &mut Context<FolderMenu>) -> impl IntoElement {
        let rows = self.rows(cx);
        let palette = cx.palette();
        div()
            .debug_selector(|| "folder-menu".to_string())
            .key_context(KEY_CONTEXT)
            .on_action(cx.listener(|menu, _: &SelectPrevious, _, cx| menu.move_selection(-1, cx)))
            .on_action(cx.listener(|menu, _: &SelectNext, _, cx| menu.move_selection(1, cx)))
            .on_action(cx.listener(|menu, _: &PickRow, _, cx| menu.pick_selected(cx)))
            .on_action(cx.listener(|_, _: &CloseMenu, _, cx| cx.emit(FolderMenuEvent::Closed)))
            .flex()
            .flex_col()
            .gap(px(2.))
            .w(WIDTH)
            .p(px(6.))
            .rounded(px(10.))
            .border_1()
            .border_color(hsla(palette.border))
            .bg(hsla(palette.raised))
            .shadow(vec![BoxShadow {
                color: Hsla::black().opacity(palette.shadow_alpha),
                offset: point(px(0.), px(8.)),
                blur_radius: px(24.),
                spread_radius: px(0.),
                inset: false,
            }])
            .child(
                div().flex().items_center().h(px(30.)).px_2().child(
                    Input::new(&self.field)
                        .appearance(false)
                        .p_0()
                        .text_role(TextRole::Body, cx),
                ),
            )
            .child(if rows.is_empty() {
                self.no_match(cx).into_any_element()
            } else {
                self.list(&rows, cx).into_any_element()
            })
            .child(div().h(px(1.)).bg(hsla(palette.border)))
            .child(self.choose_another(rows.len(), cx))
    }
}

pub fn folder_line_id(folder: &Path) -> String {
    format!("use-folder-{}", folder.display())
}

fn folder_of(row: &Row) -> Option<&Path> {
    match &row.pick {
        Pick::Folder(folder) => Some(folder),
        _ => None,
    }
}

fn with_folders_in_use(repos: &[ListedRepo], in_use: &[PathBuf]) -> Vec<ListedRepo> {
    let is_listed = |folder: &PathBuf| repos.iter().any(|repo| repo.folders.contains(folder));
    in_use
        .iter()
        .filter(|folder| !is_listed(folder))
        .map(|folder| ListedRepo {
            repo: RepoId(folder.display().to_string()),
            folders: vec![folder.clone()],
        })
        .chain(repos.iter().cloned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo(id: &str, folder: &str) -> ListedRepo {
        ListedRepo {
            repo: RepoId(id.to_string()),
            folders: vec![PathBuf::from(folder)],
        }
    }

    #[test]
    fn a_folder_in_use_that_isnt_in_a_known_repo_comes_first() {
        let repos = [repo("github.com/acme/api", "/work/api")];
        let in_use = [PathBuf::from("/work/notes"), PathBuf::from("/work/api")];
        assert_eq!(
            with_folders_in_use(&repos, &in_use),
            [
                repo("/work/notes", "/work/notes"),
                repo("github.com/acme/api", "/work/api"),
            ]
        );
    }
}
