use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Div, InteractiveElement, IntoElement, ParentElement, Pixels, Role,
    SharedString, Stateful, StatefulInteractiveElement, Styled, div, px,
};
use gpui_component::Icon;
use gpui_kit_assets::IconName;
use tako_protocol::types::SessionState;

use crate::editor::language_server::program_name;
use crate::editor::line_colors::Styles;
use crate::labels;
use crate::labels::text_search::WITH_YOUR_UNSAVED_TEXT;
use crate::palette::loop_rows::LoopPick;
use crate::palette::loops::AUTO;
use crate::palette::rows::{Again, Group, Mark, Note, Pick, Row, badge_of, on_one_line};
use crate::palette::text_rows::TextLine;
use crate::palette::text_search::FileLines;
use crate::parts::button::shortcut_hint;
use crate::parts::place_list::{PlaceLine, fill_with_code, numbered_row};
use crate::parts::repo_badge::{BadgeSize, badge_unless_scratch, repo_badge};
use crate::parts::unsaved_dot::unsaved_dot;
use crate::theme::palette::Color;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub const ROW_HEIGHT: Pixels = px(36.);
pub const HEADING_HEIGHT: Pixels = px(31.);
pub const SMALL_HEADING_HEIGHT: Pixels = px(26.);
const LINE_HEIGHT: Pixels = px(24.);
pub const FILE_HEIGHT: Pixels = px(32.);
pub const SMALL_NOTE_HEIGHT: Pixels = px(32.);
const LINE_NUMBER_WIDTH: f32 = 64.;
const PULL_REQUEST_HEIGHT: Pixels = px(50.);
const CARD_HEIGHT: Pixels = px(70.);
const CARD_HEADING_HEIGHT: Pixels = px(25.);
const MARK_WIDTH: Pixels = px(14.);
const ICON_SIZE: Pixels = px(12.);
const DOT_SIZE: Pixels = px(9.);

pub const NEW_SESSION_ROW: &str = "palette-new-session";
const LOOP_NAME_WIDTH: Pixels = px(116.);
const END_WIDTH: Pixels = px(16.);

pub fn loop_row_id(name: &str) -> String {
    format!("palette-loop-{name}")
}

pub fn row_id(pick: &Pick) -> String {
    match pick {
        Pick::NewSession(_) => NEW_SESSION_ROW.to_string(),
        Pick::Urgent(_) => "palette-urgent-task".to_string(),
        Pick::Loop(picked) => loop_row_id(&picked.name),
        Pick::Action(action) => format!("palette-action-{}", action.0.name),
        Pick::Page(page) => format!("palette-{}", page.id()),
        Pick::Settings(section) => format!("palette-{}", section.id()),
        Pick::Session(session) => format!("palette-session-{session}"),
        Pick::Repo(folder) => format!("palette-repo-{}", folder.display()),
        Pick::NoFolder => "palette-no-folder".to_string(),
        Pick::Folder(folder) => format!("palette-folder-{}", folder.display()),
        Pick::File(file) => format!("palette-file-{}", file.path.display()),
        Pick::Note(note) => format!("palette-note-{}", note.0),
        Pick::Area(area) => format!("palette-area-{}-{}", area.repo.0, area.path),
        Pick::PullRequest(_) => "palette-pull-request".to_string(),
        Pick::FilesLater => "palette-files-later".to_string(),
        Pick::Symbol(symbol) => {
            let (path, name) = (symbol.file.path.display(), &symbol.name);
            let (line, column) = symbol.file.at.map_or((0, 0), |at| (at.line, at.column));
            format!("palette-symbol-{path}:{}:{}-{name}", line + 1, column + 1)
        }
        Pick::Text(line) => {
            let place = line.to_open();
            let number = place.at.map_or(0, |at| at.line + 1);
            format!("palette-text-{}:{number}", place.path.display())
        }
    }
}

pub fn height(row: &Row) -> Pixels {
    match row.pick {
        Pick::Text(_) => LINE_HEIGHT,
        Pick::PullRequest(_) => PULL_REQUEST_HEIGHT,
        _ if row.card => CARD_HEIGHT,
        _ => ROW_HEIGHT,
    }
}

pub fn heading_height(group: &Group) -> Pixels {
    if group.rows.iter().any(|row| row.card) {
        CARD_HEADING_HEIGHT
    } else {
        HEADING_HEIGHT
    }
}

pub fn heading(
    label: SharedString,
    beside: Option<String>,
    height: Pixels,
    cx: &App,
) -> AnyElement {
    div()
        .flex()
        .flex_none()
        .items_end()
        .h(height)
        .px(px(10.))
        .pb(px(6.))
        .text_role(TextRole::Section, cx)
        .text_color(hsla(cx.palette().muted))
        .child(div().flex_1().min_w_0().truncate().child(label))
        .children(beside.map(|text| {
            div()
                .debug_selector(|| "palette-beside-the-heading".to_string())
                .flex_none()
                .text_role(TextRole::Small, cx)
                .child(text)
        }))
        .into_any_element()
}

pub fn note(note: &Note, height: Pixels, cx: &App) -> Div {
    let palette = cx.palette();
    let (selector, text, role, color) = match note {
        Note::Info(text) => ("palette-note", text, TextRole::Body, palette.muted),
        Note::Detail(text) | Note::StoppedServer { detail: text, .. } => {
            ("palette-detail-note", text, TextRole::Detail, palette.muted)
        }
        Note::Error(text) | Note::ErrorToTryAgain { error: text, .. } => {
            ("palette-error-note", text, TextRole::Detail, palette.error)
        }
    };
    div()
        .debug_selector(|| selector.to_string())
        .flex()
        .flex_none()
        .items_center()
        .h(height)
        .px(if height == SMALL_NOTE_HEIGHT {
            px(10.)
        } else {
            px(12.)
        })
        .text_role(role, cx)
        .text_color(hsla(color))
        .child(div().min_w_0().truncate().child(text.clone()))
}

fn try_again_id(again: &Again) -> String {
    match again {
        Again::Text => "search-text-again".to_string(),
        Again::Symbols => "search-symbols-again".to_string(),
        Again::Server(server) => {
            let program = program_name(server.language);
            format!("start-{program}-again-{}", server.worktree.display())
        }
    }
}

pub fn try_again(again: &Again, label: &'static str, cx: &App) -> Stateful<Div> {
    let id = try_again_id(again);
    let selector = id.clone();
    div()
        .id(SharedString::from(id))
        .debug_selector(move || selector)
        .role(Role::Button)
        .flex_none()
        .pl_3()
        .cursor_pointer()
        .text_role(TextRole::Button, cx)
        .text_color(hsla(cx.palette().tako_blue_text))
        .child(label)
}

pub fn file(file: &FileLines, cx: &App) -> AnyElement {
    let palette = cx.palette();
    let badge = badge_of(file.repo.as_ref(), &file.folder);
    let unsaved = file.is_yours.then(|| {
        div()
            .debug_selector(|| "text-search-unsaved".to_string())
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .text_role(TextRole::Small, cx)
            .text_color(hsla(palette.muted))
            .child(unsaved_dot("text-search-unsaved-dot", cx))
            .child(WITH_YOUR_UNSAVED_TEXT)
    });
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(10.))
        .h(FILE_HEIGHT)
        .px(px(10.))
        .children(badge_unless_scratch(&badge, BadgeSize::Medium, cx))
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_ellipsis_start()
                .text_role(TextRole::Mono, cx)
                .text_color(hsla(palette.text_soft))
                .child(on_one_line(&file.path_in_folder)),
        )
        .children(unsaved)
        .child(
            div()
                .flex_none()
                .ml_auto()
                .text_role(TextRole::MonoSmall, cx)
                .text_color(hsla(palette.label))
                .child(file.lines.len().to_string()),
        )
        .into_any_element()
}

pub fn line_of_text(
    row: &Row,
    line: &TextLine,
    colors: Styles,
    selected: bool,
    cx: &App,
) -> Stateful<Div> {
    let id = row_id(&row.pick);
    let selector = id.clone();
    let found = &line.file.lines[line.in_file];
    let lit = found.spans.iter();
    let code = PlaceLine {
        number: (found.at.line + 1).to_string().into(),
        text: row.title.clone().into(),
        lit: lit
            .map(|span| span.start as usize..span.end as usize)
            .collect(),
        colors,
        is_picked: selected,
    };
    let numbered = numbered_row(code.number.clone(), LINE_NUMBER_WIDTH, selected, cx);
    div()
        .id(SharedString::from(id))
        .debug_selector(move || selector)
        .role(Role::ListBoxOption)
        .aria_label(row.title.clone())
        .aria_selected(selected)
        .flex_none()
        .h(LINE_HEIGHT)
        .rounded(px(6.))
        .when(selected, |line| line.bg(hsla(cx.palette().fill)))
        .child(fill_with_code(numbered, &code, cx))
}

pub fn row(row: &Row, selected: bool, keys: Option<String>, cx: &App) -> Stateful<Div> {
    let id = row_id(&row.pick);
    let selector = id.clone();
    let line = div()
        .id(SharedString::from(id))
        .debug_selector(move || selector)
        .role(Role::ListBoxOption)
        .aria_label(row.title.clone())
        .aria_selected(selected)
        .flex()
        .flex_none()
        .h(height(row))
        .px_3()
        .when(selected, |line| line.bg(hsla(cx.palette().fill)));
    if let Pick::Loop(picked) = &row.pick {
        fill_loop(line, row, picked, selected, cx)
    } else if matches!(row.pick, Pick::PullRequest(_)) {
        fill_pull_request(line, row, selected, cx)
    } else if row.card {
        fill_card(line, row, selected, keys, cx)
    } else {
        fill_line(line, row, selected, keys, cx)
    }
}

fn fill_pull_request(line: Stateful<Div>, row: &Row, selected: bool, cx: &App) -> Stateful<Div> {
    let palette = cx.palette();
    let text = if row.waits {
        palette.faint
    } else {
        palette.text
    };
    let title = div()
        .truncate()
        .text_role(TextRole::Body, cx)
        .text_color(hsla(text))
        .child(row.title.clone());
    let detail = row.detail.clone().map(|detail| {
        div()
            .truncate()
            .text_role(TextRole::Small, cx)
            .text_color(hsla(palette.muted))
            .child(detail)
    });
    let enter = div()
        .flex_none()
        .self_center()
        .text_role(TextRole::Body, cx)
        .text_color(hsla(palette.label))
        .child(labels::ENTER_KEY);
    line.items_start()
        .gap(px(10.))
        .pt(px(8.))
        .rounded(px(6.))
        .child(mark(&row.mark, row.waits, cx))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(3.))
                .child(title)
                .children(detail),
        )
        .children(selected.then_some(enter))
}

fn fill_loop(
    line: Stateful<Div>,
    row: &Row,
    picked: &LoopPick,
    selected: bool,
    cx: &App,
) -> Stateful<Div> {
    let palette = cx.palette();
    let is_auto = picked.name == AUTO;
    let role = if is_auto {
        TextRole::Label
    } else {
        TextRole::Mono
    };
    let name = div()
        .flex_none()
        .min_w(LOOP_NAME_WIDTH)
        .text_role(role, cx)
        .text_color(hsla(palette.text))
        .child(row.title.clone());
    let about = div()
        .flex_1()
        .min_w_0()
        .truncate()
        .text_role(TextRole::Body, cx)
        .text_color(hsla(palette.muted))
        .children(row.detail.clone());
    let repo = picked.repo.clone().map(|repo| {
        div()
            .flex_none()
            .max_w(px(160.))
            .truncate()
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(palette.muted))
            .child(repo)
    });
    let end = div()
        .flex()
        .flex_none()
        .justify_center()
        .w(END_WIDTH)
        .text_role(TextRole::Body, cx)
        .text_color(hsla(palette.label));
    let end = if picked.runs_now {
        let check = icon(IconName::Check, cx).text_color(hsla(palette.tako_blue_text));
        end.debug_selector(|| "palette-loop-runs-now".to_string())
            .child(check)
    } else if selected {
        end.child(labels::ENTER_KEY)
    } else {
        end
    };
    line.items_center()
        .gap(px(10.))
        .rounded(px(6.))
        .child(name)
        .child(about)
        .children(repo)
        .child(end)
}

fn fill_line(
    line: Stateful<Div>,
    row: &Row,
    selected: bool,
    keys: Option<String>,
    cx: &App,
) -> Stateful<Div> {
    let palette = cx.palette();
    let detail_color = if selected {
        palette.label
    } else {
        palette.muted
    };
    let text = if row.waits {
        palette.faint
    } else {
        palette.text
    };
    line.items_center()
        .gap(px(10.))
        .rounded(px(6.))
        .child(mark(&row.mark, row.waits, cx))
        .child(title(row, detail_color, cx).text_color(hsla(text)))
        .when(!row.badges.is_empty(), |line| {
            line.child(div().flex().flex_none().gap_1().children(badges(row, cx)))
        })
        .children(row.detail.clone().map(|detail| {
            div()
                .flex_none()
                .max_w(px(280.))
                .truncate()
                .when(matches!(row.pick, Pick::Symbol(_)), |path| {
                    path.text_ellipsis_start()
                })
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(detail_color))
                .child(detail)
        }))
        .children(keys.map(|keys| {
            shortcut_hint(keys, cx)
                .flex_none()
                .text_color(hsla(detail_color))
        }))
}

fn title(row: &Row, detail_color: Color, cx: &App) -> Div {
    let title = div().min_w_0().truncate().child(row.title.clone());
    match &row.pick {
        Pick::Symbol(symbol) => div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(10.))
            .child(title.text_role(TextRole::Mono, cx))
            .child(
                div()
                    .flex_none()
                    .text_role(TextRole::Detail, cx)
                    .text_color(hsla(detail_color))
                    .child(symbol.word),
            ),
        Pick::File(_) => title
            .flex_1()
            .text_ellipsis_start()
            .text_role(TextRole::Mono, cx),
        _ => title.flex_1().text_role(TextRole::Body, cx),
    }
}

fn fill_card(
    card: Stateful<Div>,
    row: &Row,
    selected: bool,
    keys: Option<String>,
    cx: &App,
) -> Stateful<Div> {
    let palette = cx.palette();
    let title = div()
        .flex()
        .gap(px(10.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_role(TextRole::Message, cx)
                .line_height(px(17.))
                .text_color(hsla(palette.text))
                .child(row.title.clone()),
        )
        .when(selected, |title| {
            title.child(
                div()
                    .flex_none()
                    .text_role(TextRole::Body, cx)
                    .text_color(hsla(palette.label))
                    .child(labels::ENTER_KEY),
            )
        });
    card.flex_col()
        .gap_2()
        .pt(px(10.))
        .rounded(px(8.))
        .child(title)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(folder_pill(row, cx))
                .children(loop_pill(row, cx))
                .children(keys.map(|keys| {
                    shortcut_hint(keys, cx)
                        .debug_selector(|| "palette-task-keys".to_string())
                        .text_color(hsla(palette.label))
                })),
        )
}

fn folder_pill(row: &Row, cx: &App) -> Div {
    let palette = cx.palette();
    let pill = div()
        .debug_selector(|| "palette-task-folder".to_string())
        .flex()
        .flex_none()
        .items_center()
        .gap_1()
        .h(px(23.))
        .px_2()
        .rounded_full()
        .border_1()
        .bg(hsla(palette.raised))
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(palette.text))
        .children(badges(row, cx))
        .children(row.detail.clone());
    if row.waits {
        pill.border_dashed()
            .border_color(hsla(palette.border_strong))
    } else {
        pill.when(!row.badges.is_empty(), |pill| pill.pl_1())
            .border_color(hsla(palette.border))
    }
}

fn loop_pill(row: &Row, cx: &App) -> Option<Div> {
    let Pick::NewSession(task) = &row.pick else {
        return None;
    };
    let name = task.runs.on_the_chip()?;
    let palette = cx.palette();
    Some(
        div()
            .debug_selector(|| "palette-task-loop".to_string())
            .flex()
            .flex_none()
            .items_center()
            .h(px(23.))
            .px(px(10.))
            .rounded_full()
            .border_1()
            .border_color(hsla(palette.active))
            .bg(hsla(palette.raised))
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(palette.text))
            .child(labels::task::loop_name(name)),
    )
}

fn badges(row: &Row, cx: &App) -> Vec<Div> {
    row.badges
        .iter()
        .filter_map(|repo| badge_unless_scratch(repo, BadgeSize::Small, cx))
        .collect()
}

fn mark(mark: &Mark, waits: bool, cx: &App) -> Div {
    let slot = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .w(MARK_WIDTH);
    match mark {
        Mark::Nothing => slot,
        Mark::Icon(name) if waits => {
            slot.child(icon(*name, cx).text_color(hsla(cx.palette().faint)))
        }
        Mark::Icon(name) => slot.child(icon(*name, cx)),
        Mark::Repo(name) => slot.child(repo_badge(name, BadgeSize::Medium, cx)),
        Mark::Session(SessionState::NeedsYou) => slot.child(
            div()
                .size(DOT_SIZE)
                .rounded_full()
                .bg(hsla(cx.palette().tako_blue)),
        ),
        Mark::Session(SessionState::Running) => {
            slot.child(icon(IconName::Circle, cx).size(px(10.)))
        }
        Mark::Session(SessionState::Done) => slot.child(icon(IconName::Check, cx)),
    }
}

pub fn icon(name: IconName, cx: &App) -> Icon {
    Icon::new(name)
        .size(ICON_SIZE)
        .text_color(hsla(cx.palette().muted))
}
