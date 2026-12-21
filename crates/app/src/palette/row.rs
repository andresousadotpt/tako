use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Div, InteractiveElement, IntoElement, ParentElement, Pixels, Role,
    SharedString, Stateful, StatefulInteractiveElement, Styled, div, px,
};
use gpui_component::Icon;
use gpui_kit_assets::IconName;
use tako_protocol::types::SessionState;

use crate::palette::rows::{Mark, Pick, Row};
use crate::parts::button::shortcut_hint;
use crate::parts::repo_badge::{BadgeSize, repo_badge};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub const ROW_HEIGHT: Pixels = px(36.);
pub const HEADING_HEIGHT: Pixels = px(31.);
const MARK_WIDTH: Pixels = px(14.);
const ICON_SIZE: Pixels = px(12.);
const DOT_SIZE: Pixels = px(9.);

pub fn row_id(pick: &Pick) -> String {
    match pick {
        Pick::Action(action) => format!("palette-action-{}", action.0.name),
        Pick::Page(page) => format!("palette-{}", page.id()),
        Pick::Session(session) => format!("palette-session-{session}"),
        Pick::Repo(folder) => format!("palette-repo-{}", folder.display()),
    }
}

pub fn heading(label: &'static str, cx: &App) -> AnyElement {
    div()
        .flex()
        .flex_none()
        .items_end()
        .h(HEADING_HEIGHT)
        .px(px(10.))
        .pb(px(6.))
        .text_role(TextRole::Section, cx)
        .text_color(hsla(cx.palette().muted))
        .child(label)
        .into_any_element()
}

pub fn row(row: &Row, selected: bool, shortcut: Option<String>, cx: &App) -> Stateful<Div> {
    let palette = cx.palette();
    let id = row_id(&row.pick);
    let selector = id.clone();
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
    div()
        .id(SharedString::from(id))
        .debug_selector(move || selector)
        .role(Role::ListBoxOption)
        .aria_label(row.title.clone())
        .aria_selected(selected)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(10.))
        .h(ROW_HEIGHT)
        .px_3()
        .rounded(px(6.))
        .when(selected, |line| line.bg(hsla(palette.fill)))
        .child(mark(&row.mark, row.waits, cx))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_role(TextRole::Body, cx)
                .text_color(hsla(text))
                .child(row.title.clone()),
        )
        .when(!row.badges.is_empty(), |line| {
            line.child(
                div().flex().flex_none().gap_1().children(
                    row.badges
                        .iter()
                        .map(|repo| repo_badge(repo, BadgeSize::Small, cx)),
                ),
            )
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
        .children(shortcut.map(|keys| {
            shortcut_hint(keys, cx)
                .flex_none()
                .text_color(hsla(detail_color))
        }))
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
