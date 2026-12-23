use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Div, InteractiveElement, IntoElement, ParentElement, Pixels, Role,
    SharedString, Stateful, StatefulInteractiveElement, Styled, div, px,
};
use gpui_component::Icon;
use gpui_kit_assets::IconName;
use tako_protocol::types::SessionState;

use crate::labels;
use crate::palette::rows::{Group, Mark, Note, Pick, Row};
use crate::parts::button::shortcut_hint;
use crate::parts::repo_badge::{BadgeSize, repo_badge};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub const ROW_HEIGHT: Pixels = px(36.);
pub const HEADING_HEIGHT: Pixels = px(31.);
const CARD_HEIGHT: Pixels = px(70.);
const CARD_HEADING_HEIGHT: Pixels = px(25.);
const MARK_WIDTH: Pixels = px(14.);
const ICON_SIZE: Pixels = px(12.);
const DOT_SIZE: Pixels = px(9.);

pub fn row_id(pick: &Pick) -> String {
    match pick {
        Pick::NewSession(_) => "palette-new-session".to_string(),
        Pick::Action(action) => format!("palette-action-{}", action.0.name),
        Pick::Page(page) => format!("palette-{}", page.id()),
        Pick::Session(session) => format!("palette-session-{session}"),
        Pick::Repo(folder) => format!("palette-repo-{}", folder.display()),
        Pick::Folder(folder) => format!("palette-folder-{}", folder.display()),
        Pick::File(file) => format!("palette-file-{}", file.path.display()),
        Pick::FilesLater => "palette-files-later".to_string(),
    }
}

pub fn height(row: &Row) -> Pixels {
    if row.card { CARD_HEIGHT } else { ROW_HEIGHT }
}

pub fn heading_height(group: &Group) -> Pixels {
    if group.rows.iter().any(|row| row.card) {
        CARD_HEADING_HEIGHT
    } else {
        HEADING_HEIGHT
    }
}

pub fn heading(label: SharedString, height: Pixels, cx: &App) -> AnyElement {
    div()
        .flex()
        .flex_none()
        .items_end()
        .h(height)
        .px(px(10.))
        .pb(px(6.))
        .text_role(TextRole::Section, cx)
        .text_color(hsla(cx.palette().muted))
        .child(div().min_w_0().truncate().child(label))
        .into_any_element()
}

pub fn note(note: &Note, cx: &App) -> AnyElement {
    let palette = cx.palette();
    let (selector, text, role, color) = match note {
        Note::Info(text) => ("palette-note", text, TextRole::Body, palette.muted),
        Note::CutShort(text) => (
            "palette-cut-short-note",
            text,
            TextRole::Detail,
            palette.muted,
        ),
        Note::Error(text) => ("palette-error-note", text, TextRole::Detail, palette.error),
    };
    div()
        .debug_selector(|| selector.to_string())
        .flex()
        .flex_none()
        .items_center()
        .h(ROW_HEIGHT)
        .px_3()
        .text_role(role, cx)
        .text_color(hsla(color))
        .child(div().min_w_0().truncate().child(text.clone()))
        .into_any_element()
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
    if row.card {
        fill_card(line, row, selected, keys, cx)
    } else {
        fill_line(line, row, selected, keys, cx)
    }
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
        .child(title(row, cx).text_color(hsla(text)))
        .when(!row.badges.is_empty(), |line| {
            line.child(div().flex().flex_none().gap_1().children(badges(row, cx)))
        })
        .children(row.detail.clone().map(|detail| {
            div()
                .flex_none()
                .max_w(px(280.))
                .truncate()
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

fn title(row: &Row, cx: &App) -> Div {
    let title = div().flex_1().min_w_0().truncate().child(row.title.clone());
    if matches!(row.pick, Pick::File(_)) {
        title.text_ellipsis_start().text_role(TextRole::Mono, cx)
    } else {
        title.text_role(TextRole::Body, cx)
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
    if row.badges.is_empty() {
        pill.border_dashed()
            .border_color(hsla(palette.border_strong))
    } else {
        pill.pl_1().border_color(hsla(palette.border))
    }
}

fn badges(row: &Row, cx: &App) -> Vec<Div> {
    row.badges
        .iter()
        .map(|repo| repo_badge(repo, BadgeSize::Small, cx))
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
        Mark::Icon(name) if waits => {
            slot.child(icon(*name, cx).text_color(hsla(cx.palette().faint)))
        }
        Mark::Icon(name) => slot.child(icon(*name, cx)),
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
