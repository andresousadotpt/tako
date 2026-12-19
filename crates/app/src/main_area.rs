use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};
use gpui_component::ActiveTheme;
use tako_protocol::types::{SessionId, SessionSummary};

use crate::link_state::{Banner, BannerAction};
use crate::pages::{EmptyState, NO_SESSION};
use crate::sessions;
use crate::trust_view::{self, SessionTrust};
use crate::workspace::{Selection, Workspace};

pub fn render(
    selection: &Selection,
    sessions: &[SessionSummary],
    banner: Option<Banner>,
    trust: Option<&SessionTrust>,
    cx: &Context<Workspace>,
) -> impl IntoElement {
    div()
        .id("main-area")
        .debug_selector(|| "main-area".to_string())
        .flex()
        .flex_col()
        .flex_1()
        .h_full()
        .children(banner.map(|banner| banner_bar(banner, cx)))
        .child(trusted_content(trust, selection, sessions, cx))
}

fn trusted_content(
    trust: Option<&SessionTrust>,
    selection: &Selection,
    sessions: &[SessionSummary],
    cx: &Context<Workspace>,
) -> gpui::AnyElement {
    match trust {
        Some(SessionTrust::Prompt(report)) => div()
            .flex()
            .flex_col()
            .flex_1()
            .items_center()
            .child(trust_view::prompt(report, cx))
            .into_any_element(),
        Some(SessionTrust::PutOff(report)) => div()
            .flex()
            .flex_col()
            .flex_1()
            .child(trust_view::banner(report, cx))
            .child(content(selection, sessions, cx))
            .into_any_element(),
        None => content(selection, sessions, cx).into_any_element(),
    }
}

fn content(
    selection: &Selection,
    sessions: &[SessionSummary],
    cx: &Context<Workspace>,
) -> impl IntoElement {
    match selection {
        Selection::Home => empty_state(NO_SESSION.title, NO_SESSION.body.to_string(), cx),
        Selection::Page(page) => {
            let EmptyState { title, body } = page.empty_state();
            empty_state(title, body.to_string(), cx)
        }
        Selection::Session(session) => session_start(session, sessions, cx),
    }
}

fn session_start(
    session: &SessionId,
    sessions: &[SessionSummary],
    cx: &Context<Workspace>,
) -> gpui::Div {
    let body = format!(
        "This session works in {}.",
        sessions::title_of(session, sessions)
    );
    empty_state(NO_SESSION.title, body, cx)
}

fn empty_state(title: &'static str, body: String, cx: &Context<Workspace>) -> gpui::Div {
    div()
        .debug_selector(|| "empty-state".to_string())
        .flex()
        .flex_col()
        .flex_1()
        .items_center()
        .justify_center()
        .gap_2()
        .p_8()
        .child(
            div()
                .text_xl()
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
        .child(
            div()
                .max_w(px(420.))
                .text_sm()
                .text_center()
                .text_color(cx.theme().muted_foreground)
                .child(body),
        )
}

fn banner_bar(banner: Banner, cx: &Context<Workspace>) -> impl IntoElement {
    let theme = cx.theme();
    div()
        .debug_selector(|| "banner".to_string())
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .px_4()
        .py_2()
        .text_sm()
        .bg(theme.secondary)
        .border_b_1()
        .border_color(theme.border)
        .child(banner.message)
        .children(banner.action.map(|action| banner_button(action, cx)))
}

fn banner_button(action: BannerAction, cx: &Context<Workspace>) -> impl IntoElement {
    let theme = cx.theme();
    div()
        .id("banner-action")
        .debug_selector(|| "banner-action".to_string())
        .px_3()
        .py_1()
        .rounded(px(6.))
        .cursor_pointer()
        .bg(theme.primary)
        .text_color(theme.primary_foreground)
        .on_click(cx.listener(move |workspace, _, _, cx| workspace.act_on_banner(action, cx)))
        .child(action.label())
}
