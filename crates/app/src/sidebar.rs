use std::sync::{Arc, LazyLock};

use gpui::{
    AnyElement, Context, Image, ImageFormat, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, div, img, px,
};
use gpui_component::ActiveTheme;
use tako_protocol::types::SessionSummary;

use crate::link_state::arms_working;
use crate::pages::{NO_SESSIONS_YET, Page};
use crate::sessions;
use crate::workspace::{Selection, Workspace};

pub const WIDTH: f32 = 260.;

static LOGO: LazyLock<Arc<Image>> = LazyLock::new(|| {
    let png = include_bytes!("../../../assets/logo/png/tako-64.png");
    Arc::new(Image::from_bytes(ImageFormat::Png, png.to_vec()))
});

pub fn session_element_id(summary: &SessionSummary) -> SharedString {
    format!("session-{}", summary.session).into()
}

pub fn render(
    selection: &Selection,
    sessions: &[SessionSummary],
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
        .child(header())
        .children(Page::ALL.map(|page| nav_item(page, selection, cx)))
        .child(section_label("Sessions", cx))
        .children(session_items(selection, sessions, cx))
        .child(div().flex_1())
        .child(footer(arms, cx))
}

fn header() -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap_2()
        .px_2()
        .pb_3()
        .child(img(Arc::clone(&LOGO)).size(px(20.)).rounded(px(4.)))
        .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child("tako"))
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
    cx: &Context<Workspace>,
) -> Vec<AnyElement> {
    if sessions.is_empty() {
        let empty = div()
            .px_2()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(NO_SESSIONS_YET);
        return vec![empty.into_any_element()];
    }
    sessions
        .iter()
        .map(|summary| session_item(summary, selection, cx))
        .collect()
}

fn session_item(
    summary: &SessionSummary,
    selection: &Selection,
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
        .child(sessions::title(summary))
        .into_any_element()
}

fn row(id: SharedString, selected: bool, cx: &Context<Workspace>) -> gpui::Stateful<gpui::Div> {
    let theme = cx.theme();
    let hover = theme.sidebar_accent;
    let row = div()
        .id(id)
        .px_2()
        .py_1()
        .rounded(px(6.))
        .text_sm()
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
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(label)
}

fn footer(arms: u32, cx: &Context<Workspace>) -> impl IntoElement {
    div()
        .px_2()
        .pt_2()
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(arms_working(arms))
}
