use std::collections::BTreeSet;
use std::sync::{Arc, LazyLock};

use gpui::{
    AnyElement, App, Context, Image, ImageFormat, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, div, img, px,
};
use gpui_component::ActiveTheme;
use tako_protocol::types::{SessionId, SessionSummary};

use crate::labels;
use crate::link_state::arms_working;
use crate::pages::{NO_SESSIONS_YET, Page};
use crate::sessions;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::workspace::{Selection, Workspace};

pub const WIDTH: f32 = 260.;

static LOGO: LazyLock<Arc<Image>> = LazyLock::new(|| {
    let png = include_bytes!("../../../assets/logo/png/tako-64.png");
    Arc::new(Image::from_bytes(ImageFormat::Png, png.to_vec()))
});

pub fn session_element_id(summary: &SessionSummary) -> SharedString {
    format!("session-{}", summary.session).into()
}

pub fn needs_you_id(summary: &SessionSummary) -> String {
    format!("needs-you-{}", summary.session)
}

pub fn render(
    selection: &Selection,
    sessions: &[SessionSummary],
    needing_you: &BTreeSet<SessionId>,
    arms: u32,
    cx: &Context<Workspace>,
) -> impl IntoElement {
    let theme = cx.theme();
    div()
        .id("sidebar")
        .debug_selector(|| "sidebar".to_string())
        .flex()
        .flex_col()
        .flex_none()
        .w(px(WIDTH))
        .h_full()
        .p_3()
        .gap_1()
        .bg(theme.sidebar)
        .text_color(theme.sidebar_foreground)
        .border_r_1()
        .border_color(theme.sidebar_border)
        .child(header(cx))
        .children(Page::ALL.map(|page| nav_item(page, selection, cx)))
        .child(section_label("Sessions", cx))
        .children(session_items(selection, sessions, needing_you, cx))
        .child(div().flex_1())
        .child(footer(arms, cx))
}

fn header(cx: &App) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap_2()
        .px_2()
        .pb_3()
        .child(img(Arc::clone(&LOGO)).size(px(20.)).rounded(px(4.)))
        .child(div().text_role(TextRole::Heading, cx).child("tako"))
}

fn nav_item(page: Page, selection: &Selection, cx: &Context<Workspace>) -> AnyElement {
    let selected = selection == &Selection::Page(page);
    row(page.id().into(), selected, cx)
        .debug_selector(move || page.id().to_string())
        .on_click(
            cx.listener(move |workspace, _, _, cx| workspace.select(Selection::Page(page), cx)),
        )
        .child(page.label())
        .into_any_element()
}

fn session_items(
    selection: &Selection,
    sessions: &[SessionSummary],
    needing_you: &BTreeSet<SessionId>,
    cx: &Context<Workspace>,
) -> Vec<AnyElement> {
    if sessions.is_empty() {
        let empty = div()
            .px_2()
            .text_role(TextRole::Body, cx)
            .text_color(cx.theme().muted_foreground)
            .child(NO_SESSIONS_YET);
        return vec![empty.into_any_element()];
    }
    sessions
        .iter()
        .map(|summary| {
            let needs_you = needing_you.contains(&summary.session);
            session_item(summary, selection, needs_you, cx)
        })
        .collect()
}

fn session_item(
    summary: &SessionSummary,
    selection: &Selection,
    needs_you: bool,
    cx: &Context<Workspace>,
) -> AnyElement {
    let session = summary.session.clone();
    let selected = selection == &Selection::Session(session.clone());
    let id = session_element_id(summary);
    let selector = id.to_string();
    row(id, selected, cx)
        .debug_selector(move || selector)
        .on_click(cx.listener(move |workspace, _, _, cx| {
            workspace.select(Selection::Session(session.clone()), cx)
        }))
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .child(sessions::title(summary))
        .children(needs_you.then(|| needs_you_mark(summary, cx)))
        .into_any_element()
}

fn needs_you_mark(summary: &SessionSummary, cx: &Context<Workspace>) -> impl IntoElement {
    let selector = needs_you_id(summary);
    div()
        .debug_selector(move || selector)
        .flex_none()
        .text_role(TextRole::Detail, cx)
        .text_color(cx.theme().warning)
        .child(labels::NEEDS_YOU)
}

fn row(id: SharedString, selected: bool, cx: &Context<Workspace>) -> gpui::Stateful<gpui::Div> {
    let theme = cx.theme();
    let hover = theme.sidebar_accent;
    let row = div()
        .id(id)
        .px_2()
        .py_1()
        .rounded(px(6.))
        .text_role(TextRole::Body, cx)
        .cursor_pointer()
        .hover(move |style| style.bg(hover));
    if selected {
        row.bg(theme.sidebar_accent)
            .text_color(theme.sidebar_accent_foreground)
    } else {
        row
    }
}

fn section_label(label: &'static str, cx: &Context<Workspace>) -> impl IntoElement {
    div()
        .px_2()
        .pt_4()
        .pb_1()
        .text_role(TextRole::Detail, cx)
        .text_color(cx.theme().muted_foreground)
        .child(label)
}

fn footer(arms: u32, cx: &Context<Workspace>) -> impl IntoElement {
    div()
        .px_2()
        .pt_2()
        .text_role(TextRole::Detail, cx)
        .text_color(cx.theme().muted_foreground)
        .child(arms_working(arms))
}
