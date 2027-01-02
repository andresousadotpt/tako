use std::sync::{Arc, LazyLock};

use gpui::{
    App, Context, Entity, Image, ImageFormat, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, img, px,
};
use gpui_component::ActiveTheme;

use crate::arms_page::ArmsPage;
use crate::bots_page::BotsPage;
use crate::brain_map::BrainMap;
use crate::link_state::{Banner, BannerAction};
use crate::new_session::NewSessionView;
use crate::notes_page::NotesPage;
use crate::pages::{EmptyState, Page};
use crate::parts::button::NamedButton;
use crate::practice_page::PracticePage;
use crate::progress_page::ProgressPage;
use crate::repos_page::ReposPage;
use crate::schedules_page::SchedulesPage;
use crate::session_view::SessionView;
use crate::settings_page::SettingsPage;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};
use crate::workspace::{Selection, Workspace};

const LOGO_SIZE: f32 = 40.;

static LOGO: LazyLock<Arc<Image>> = LazyLock::new(|| {
    let png = include_bytes!("../../../assets/logo/png/tako-128.png");
    Arc::new(Image::from_bytes(ImageFormat::Png, png.to_vec()))
});

pub struct Views<'a> {
    pub session: &'a Entity<SessionView>,
    pub new_session: &'a Entity<NewSessionView>,
    pub settings: &'a Entity<SettingsPage>,
    pub arms: &'a Entity<ArmsPage>,
    pub bots: &'a Entity<BotsPage>,
    pub brain_map: &'a Entity<BrainMap>,
    pub notes: &'a Entity<NotesPage>,
    pub practice: &'a Entity<PracticePage>,
    pub repos: &'a Entity<ReposPage>,
    pub schedules: &'a Entity<SchedulesPage>,
    pub progress: &'a Entity<ProgressPage>,
}

pub fn render(
    selection: &Selection,
    views: &Views,
    banner: Option<Banner>,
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
        .child(content(selection, views, cx))
}

fn content(selection: &Selection, views: &Views, cx: &Context<Workspace>) -> gpui::AnyElement {
    match selection {
        Selection::Home => views.new_session.clone().into_any_element(),
        Selection::Page(Page::Bots) => views.bots.clone().into_any_element(),
        Selection::Page(Page::BrainMap) => views.brain_map.clone().into_any_element(),
        Selection::Page(Page::Notes) => views.notes.clone().into_any_element(),
        Selection::Page(Page::Practice) => views.practice.clone().into_any_element(),
        Selection::Page(Page::Repos) => views.repos.clone().into_any_element(),
        Selection::Page(Page::Schedules) => views.schedules.clone().into_any_element(),
        Selection::Page(Page::Progress) => views.progress.clone().into_any_element(),
        Selection::Page(page) => match page.empty_state() {
            Some(empty) => empty_state(&empty, cx).into_any_element(),
            None => views.arms.clone().into_any_element(),
        },
        Selection::Settings => views.settings.clone().into_any_element(),
        Selection::Session(_) => views.session.clone().into_any_element(),
    }
}

pub fn hero(title: &'static str, subtitle: String, cx: &App) -> gpui::Div {
    let palette = cx.palette();
    div()
        .debug_selector(|| "hero".to_string())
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

pub fn empty_state(empty: &EmptyState, cx: &App) -> gpui::Div {
    div()
        .debug_selector(|| "empty-state".to_string())
        .flex()
        .flex_col()
        .flex_1()
        .items_center()
        .justify_center()
        .gap_2()
        .p_8()
        .child(div().text_role(TextRole::Title, cx).child(empty.title))
        .child(
            div()
                .max_w(px(420.))
                .text_role(TextRole::Body, cx)
                .text_center()
                .text_color(cx.theme().muted_foreground)
                .child(empty.body),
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
        .button_named(action.label())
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
