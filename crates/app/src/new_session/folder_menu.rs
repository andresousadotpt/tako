use std::cmp::Reverse;
use std::path::{Path, PathBuf};

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, AppContext, BoxShadow, Context, Div, Entity, EventEmitter, FocusHandle,
    Focusable, Hsla, InteractiveElement, IntoElement, ParentElement, Pixels, Render, Role,
    ScrollHandle, SharedString, Stateful, StatefulInteractiveElement, Styled, Subscription, Window,
    actions, div, point, px,
};
use gpui_component::input::{Input, InputEvent, InputState};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use tako_protocol::storage::{ListedRepo, RepoId, RepoListResult};

use crate::labels;
use crate::palette::rows::{self, Pick, Row};
use crate::parts::button::shortcut_hint;
use crate::parts::repo_badge::{BadgeSize, repo_badge};
use crate::sessions::folder_name;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

actions!(
    folder_menu,
    [SelectPrevious, SelectNext, PickRow, CloseMenu]
);

const WIDTH: Pixels = px(340.);
const LIST_ROOM: Pixels = px(254.);
const CHECK_WIDTH: Pixels = px(11.);
const DETAIL_WIDTH: Pixels = px(200.);
const ROW_RADIUS: Pixels = px(6.);
const YOUR_ROW_BORDER: Pixels = px(1.5);
const CHECK: &str = "✓";
pub const NO_FOLDER_LINE: &str = "use-no-folder";
const KEY_CONTEXT: &str = "FolderMenu";
pub const FIELD_CONTEXT: Option<&str> = Some("FolderMenu > Input");

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderMenuEvent {
    NoFolder,
    Toggled(PathBuf),
    ChooseAnother,
    Closed,
}

impl EventEmitter<FolderMenuEvent> for FolderMenu {}

pub struct FolderMenu {
    field: Entity<InputState>,
    known: RepoListResult,
    home: Option<PathBuf>,
    in_use: Vec<PathBuf>,
    selected: usize,
    scroll: ScrollHandle,
    _changes: Subscription,
}

impl FolderMenu {
    pub fn new(
        known: RepoListResult,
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
        let known = newest_first(known, in_use);
        let first_in_use = in_use.first().map(PathBuf::as_path);
        let is_your_row = |row: &Row| first_in_use.is_none() || folder_of(row) == first_in_use;
        let selected = rows::folder_rows("", &known.repos, None)
            .iter()
            .position(is_your_row)
            .unwrap_or_default();
        FolderMenu {
            field,
            known,
            home: std::env::home_dir(),
            in_use: in_use.to_vec(),
            selected,
            scroll: ScrollHandle::new(),
            _changes: changes,
        }
    }

    pub fn check(&mut self, folders: Vec<PathBuf>, cx: &mut Context<FolderMenu>) {
        self.in_use = folders;
        cx.notify();
    }

    fn rows(&self, cx: &App) -> Vec<Row> {
        rows::folder_rows(&self.field.read(cx).value(), &self.known.repos, None)
    }

    fn is_checked(&self, folder: &Path) -> bool {
        self.in_use.iter().any(|used| used == folder)
    }

    fn shares_its_name(&self, folder: &Path) -> bool {
        let name = folder_name(folder);
        self.known
            .repos
            .iter()
            .flat_map(|repo| &repo.folders)
            .any(|other| other != folder && folder_name(other) == name)
    }

    fn detail(&self, folder: &Path) -> Option<String> {
        if self.shares_its_name(folder) {
            return Some(labels::home_path(folder, self.home.as_deref()));
        }
        let seconds = i64::try_from(*self.known.last_used.get(folder)?).ok()?;
        let last_used = Timestamp::from_second(seconds).ok()?;
        Some(labels::how_long_ago(
            last_used,
            Timestamp::now(),
            &TimeZone::system(),
        ))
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
        let rows = self.rows(cx);
        cx.emit(match rows.get(self.selected).map(|row| &row.pick) {
            Some(Pick::Folder(folder)) => FolderMenuEvent::Toggled(folder.clone()),
            Some(Pick::NoFolder) => FolderMenuEvent::NoFolder,
            _ => FolderMenuEvent::ChooseAnother,
        });
    }

    fn line(&self, index: usize, id: SharedString, cx: &Context<FolderMenu>) -> Stateful<Div> {
        let selector = id.to_string();
        let is_your_row = self.selected == index;
        let border = is_your_row.then(|| your_row_border(&selector, cx));
        div()
            .id(id)
            .debug_selector(move || selector)
            .role(Role::ListBoxOption)
            .aria_selected(is_your_row)
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .h(px(30.))
            .px_2()
            .rounded(ROW_RADIUS)
            .text_role(TextRole::Body, cx)
            .cursor_pointer()
            .children(border)
            .on_mouse_move(cx.listener(move |menu, _, _, cx| menu.select(index, cx)))
            .on_click(cx.listener(move |menu, _, _, cx| {
                menu.select(index, cx);
                menu.pick_selected(cx);
            }))
    }

    fn folder_line(&self, index: usize, row: &Row, cx: &Context<FolderMenu>) -> Option<AnyElement> {
        let folder = folder_of(row)?;
        let path = folder.display().to_string();
        let checked = self.is_checked(folder);
        let line = self
            .line(index, folder_line_id(folder).into(), cx)
            .aria_label(row.title.clone())
            .when(checked, |line| line.bg(hsla(cx.palette().fill)))
            .child(check(checked, &path, cx))
            .child(repo_badge(&path, BadgeSize::Large, cx))
            .child(name(row.title.clone(), checked, cx))
            .children(self.detail(folder).map(|text| detail(text, cx)));
        Some(line.into_any_element())
    }

    fn no_folder_line(&self, index: usize, row: &Row, cx: &Context<FolderMenu>) -> AnyElement {
        let checked = self.in_use.is_empty();
        self.line(index, NO_FOLDER_LINE.into(), cx)
            .aria_label(row.title.clone())
            .when(checked, |line| line.bg(hsla(cx.palette().fill)))
            .child(check(checked, NO_FOLDER_LINE, cx))
            .child(name(row.title.clone(), checked, cx))
            .children(row.detail.clone().map(|text| detail(text, cx)))
            .into_any_element()
    }

    fn list(&self, rows: &[Row], cx: &Context<FolderMenu>) -> impl IntoElement {
        let lines = rows
            .iter()
            .enumerate()
            .filter_map(|(index, row)| match row.pick {
                Pick::NoFolder => Some(self.no_folder_line(index, row, cx)),
                _ => self.folder_line(index, row, cx),
            });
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

fn your_row_border(row: &str, cx: &App) -> Div {
    let selector = format!("your-row-{row}");
    div()
        .debug_selector(move || selector)
        .absolute()
        .inset_0()
        .rounded(ROW_RADIUS)
        .border(YOUR_ROW_BORDER)
        .border_color(hsla(cx.palette().active))
}

pub fn folder_line_id(folder: &Path) -> String {
    format!("use-folder-{}", folder.display())
}

fn check(is_checked: bool, what: &str, cx: &App) -> Div {
    let selector = format!("checked-{what}");
    div()
        .flex_none()
        .w(CHECK_WIDTH)
        .text_role(TextRole::Button, cx)
        .text_color(hsla(cx.palette().tako_blue_text))
        .when(is_checked, |mark| {
            mark.debug_selector(|| selector).child(CHECK)
        })
}

fn name(title: String, is_checked: bool, cx: &App) -> Div {
    let role = if is_checked {
        TextRole::Label
    } else {
        TextRole::Body
    };
    div()
        .flex_1()
        .min_w_0()
        .truncate()
        .text_role(role, cx)
        .text_color(hsla(cx.palette().text))
        .child(title)
}

fn detail(text: String, cx: &App) -> Div {
    let selector = format!("folder-detail-{text}");
    div()
        .debug_selector(|| selector)
        .flex_none()
        .max_w(DETAIL_WIDTH)
        .truncate()
        .text_role(TextRole::Small, cx)
        .text_color(hsla(cx.palette().muted))
        .child(text)
}

fn folder_of(row: &Row) -> Option<&Path> {
    match &row.pick {
        Pick::Folder(folder) => Some(folder),
        _ => None,
    }
}

fn newest_first(known: RepoListResult, in_use: &[PathBuf]) -> RepoListResult {
    let is_known = |folder: &PathBuf| known.repos.iter().any(|repo| repo.folders.contains(folder));
    let only_picked = in_use
        .iter()
        .filter(|folder| !is_known(folder))
        .map(|folder| one_folder(RepoId(folder.display().to_string()), folder));
    let mut from_sessions: Vec<ListedRepo> = known
        .repos
        .iter()
        .flat_map(|repo| {
            repo.folders
                .iter()
                .map(|folder| one_folder(repo.repo.clone(), folder))
        })
        .collect();
    from_sessions.sort_by_key(|repo| Reverse(known.last_used.get(&repo.folders[0])));
    RepoListResult {
        repos: only_picked.chain(from_sessions).collect(),
        last_used: known.last_used,
    }
}

fn one_folder(repo: RepoId, folder: &Path) -> ListedRepo {
    ListedRepo {
        repo,
        folders: vec![folder.to_path_buf()],
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    fn repo(id: &str, folders: &[&str]) -> ListedRepo {
        ListedRepo {
            repo: RepoId(id.to_string()),
            folders: folders.iter().map(PathBuf::from).collect(),
        }
    }

    fn folders(listed: &RepoListResult) -> Vec<&Path> {
        listed
            .repos
            .iter()
            .flat_map(|repo| &repo.folders)
            .map(PathBuf::as_path)
            .collect()
    }

    #[test]
    fn a_folder_you_just_picked_comes_before_the_known_ones() {
        let known = RepoListResult {
            repos: vec![repo("github.com/acme/api", &["/work/api"])],
            ..RepoListResult::default()
        };
        let in_use = [PathBuf::from("/work/notes"), PathBuf::from("/work/api")];
        assert_eq!(
            folders(&newest_first(known, &in_use)),
            [Path::new("/work/notes"), Path::new("/work/api")]
        );
    }

    #[test]
    fn the_folder_you_used_last_comes_first_whatever_its_repo() {
        let known = RepoListResult {
            repos: vec![
                repo("github.com/acme/api", &["/work/api", "/old/api"]),
                repo("github.com/acme/web", &["/work/web"]),
            ],
            last_used: BTreeMap::from([
                (PathBuf::from("/work/api"), 30),
                (PathBuf::from("/old/api"), 10),
                (PathBuf::from("/work/web"), 20),
            ]),
        };
        assert_eq!(
            folders(&newest_first(known, &[])),
            ["/work/api", "/work/web", "/old/api"].map(Path::new)
        );
    }
}
