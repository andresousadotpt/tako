use std::sync::{Arc, LazyLock};

use gpui::{
    App, Context, Entity, Image, ImageFormat, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, img, px,
};
use gpui_component::ActiveTheme;

use crate::link_state::{Banner, BannerAction};
use crate::new_session::NewSessionView;
use crate::pages::{EmptyState, NO_SESSION};
use crate::session_view::SessionView;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};
use crate::trust_view::{self, SessionTrust};
use crate::workspace::{Selection, Workspace};

const LOGO_SIZE: f32 = 40.;

static LOGO: LazyLock<Arc<Image>> = LazyLock::new(|| {
    let png = include_bytes!("../../../assets/logo/png/tako-128.png");
    Arc::new(Image::from_bytes(ImageFormat::Png, png.to_vec()))
});

pub fn render(
    selection: &Selection,
    session_view: &Entity<SessionView>,
    new_session_view: &Entity<NewSessionView>,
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
        .min_w_0()
        .h_full()
        .children(banner.map(|banner| banner_bar(banner, cx)))
        .child(trusted_content(
            trust,
            selection,
            session_view,
            new_session_view,
            cx,
        ))
}

fn trusted_content(
    trust: Option<&SessionTrust>,
    selection: &Selection,
    session_view: &Entity<SessionView>,
    new_session_view: &Entity<NewSessionView>,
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
            .child(content(selection, session_view, new_session_view, cx))
            .into_any_element(),
        None => content(selection, session_view, new_session_view, cx).into_any_element(),
    }
}

fn content(
    selection: &Selection,
    session_view: &Entity<SessionView>,
    new_session_view: &Entity<NewSessionView>,
    cx: &Context<Workspace>,
) -> gpui::AnyElement {
    match selection {
        Selection::Home if new_session_view.read(cx).knows_a_folder() => {
            new_session_view.clone().into_any_element()
        }
        Selection::Home => page_with_no_folder(cx).into_any_element(),
        Selection::Page(page) => {
            let EmptyState { title, body } = page.empty_state();
            empty_state(title, body.to_string(), cx).into_any_element()
        }
        Selection::Session(_) => session_view.clone().into_any_element(),
    }
}

fn page_with_no_folder(cx: &Context<Workspace>) -> gpui::Div {
    div()
        .debug_selector(|| "empty-state".to_string())
        .flex()
        .flex_col()
        .flex_1()
        .items_center()
        .justify_center()
        .p_8()
        .bg(hsla(cx.palette().background))
        .child(hero(NO_SESSION.title, NO_SESSION.body.to_string(), cx))
}

pub fn hero(title: &'static str, subtitle: String, cx: &App) -> gpui::Div {
    let palette = cx.palette();
    div()
        .flex()
        .flex_col()
        .items_center()
        .child(
            img(LOGO.clone())
                .debug_selector(|| "hero-logo".to_string())
                .size(px(LOGO_SIZE))
                .rounded(px(10.))
                .mb_2(),
        )
        .child(
            div()
                .text_role(TextRole::Hero, cx)
                .text_color(hsla(palette.text))
                .child(title),
        )
        .child(
            div()
                .mt_2()
                .text_role(TextRole::Body, cx)
                .text_center()
                .text_color(hsla(palette.muted))
                .child(subtitle),
        )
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
        .child(div().text_role(TextRole::Title, cx).child(title))
        .child(
            div()
                .max_w(px(420.))
                .text_role(TextRole::Body, cx)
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
        .text_role(TextRole::Body, cx)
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
