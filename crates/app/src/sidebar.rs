use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, LazyLock};

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Context, Div, Entity, FontWeight, Image, ImageFormat, InteractiveElement,
    IntoElement, MouseButton, MouseDownEvent, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Window, div, img, px,
};
use gpui_component::input::{Input, InputState};
use gpui_component::{Icon, IconName, Sizable};
use tako_protocol::types::{SessionId, SessionState, SessionSummary};

use crate::actions::ToggleCommandPalette;
use crate::bots_page::labels::stuck;
use crate::delete_session::DeleteSession;
use crate::delete_session::row::{DeleteState, state_line};
use crate::labels;
use crate::link_state::arms_working;
use crate::pages::{NO_SESSIONS_YET, Page};
use crate::parts::button::{NamedButton, shortcut_hint, text_button};
use crate::parts::hover_text::hover_text;
use crate::parts::repo_badge::{BadgeSize, repo_badge, repo_name};
use crate::rename_session::RenameSession;
use crate::schedules_page::labels::failed;
use crate::session_status::{StatusLine, Tone};
use crate::sessions;
use crate::settings_page;
use crate::shell;
use crate::text_width::text_width;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};
use crate::workspace::{Selection, Workspace};

pub const WIDTH: f32 = 260.;
const AROUND_A_TITLE: f32 = 2. * (12. + 8.) + 1.;
const ROOM_FOR_A_TITLE: f32 = WIDTH - AROUND_A_TITLE;
const TRAFFIC_LIGHTS_HEIGHT: f32 = 46.;
const ICON_SIZE: f32 = 14.;

static LOGO: LazyLock<Arc<Image>> = LazyLock::new(|| {
    let png = include_bytes!("../../../assets/logo/png/tako-64.png");
    Arc::new(Image::from_bytes(ImageFormat::Png, png.to_vec()))
});

pub struct SidebarData<'a> {
    pub selection: &'a Selection,
    pub sessions: &'a [SessionSummary],
    pub search: &'a Entity<InputState>,
    pub lines: &'a BTreeMap<SessionId, StatusLine>,
    pub deletes: &'a DeleteSession,
    pub rename: &'a Entity<RenameSession>,
    pub arms: u32,
    pub ready: usize,
    pub repos: usize,
    pub failed_schedules: usize,
    pub stuck_bots: usize,
    pub window: &'a Window,
}

pub fn session_element_id(summary: &SessionSummary) -> SharedString {
    format!("session-{}", summary.session).into()
}

pub fn group_row_id(summary: &SessionSummary) -> String {
    format!("{}-{}", group_id(summary.state), summary.session)
}

fn group_id(state: SessionState) -> &'static str {
    match state {
        SessionState::NeedsYou => "needs-you",
        SessionState::Running => "running",
        SessionState::Done => "done",
    }
}

fn group_heading(state: SessionState) -> &'static str {
    match state {
        SessionState::NeedsYou => labels::NEEDS_YOU,
        SessionState::Running => labels::RUNNING,
        SessionState::Done => labels::DONE,
    }
}

const GROUP_ORDER: [SessionState; 3] = [
    SessionState::NeedsYou,
    SessionState::Running,
    SessionState::Done,
];

pub fn matches_search(summary: &SessionSummary, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    let is_named = |name: &String| name.to_lowercase().contains(&query);
    query.is_empty() || sessions::names_to_search(summary).iter().any(is_named)
}

pub fn render(data: SidebarData, cx: &Context<Workspace>) -> impl IntoElement {
    let palette = cx.palette();
    div()
        .id("sidebar")
        .debug_selector(|| "sidebar".to_string())
        .flex()
        .flex_col()
        .flex_none()
        .w(px(WIDTH))
        .h_full()
        .px_3()
        .pb_3()
        .bg(hsla(palette.sidebar))
        .text_color(hsla(palette.text_soft))
        .border_r_1()
        .border_color(hsla(palette.border))
        .child(traffic_lights_space())
        .child(brand(cx))
        .child(new_session(cx))
        .child(nav(&data, cx))
        .children(sessions(&data, cx))
        .child(footer(&data, cx))
}

fn traffic_lights_space() -> impl IntoElement {
    div()
        .id("title-bar")
        .flex_none()
        .h(px(TRAFFIC_LIGHTS_HEIGHT))
        .on_mouse_down(MouseButton::Left, move_window)
}

pub fn move_window(event: &MouseDownEvent, window: &mut Window, _: &mut App) {
    if event.click_count == 2 {
        window.titlebar_double_click();
    } else {
        window.start_window_move();
    }
}

fn brand(cx: &App) -> impl IntoElement {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap_2()
        .h(px(30.))
        .px_2()
        .child(img(Arc::clone(&LOGO)).size(px(20.)).rounded(px(4.)))
        .child(
            div()
                .text_role(TextRole::Heading, cx)
                .font_weight(FontWeight::BOLD)
                .text_color(hsla(cx.palette().text))
                .child("tako"),
        )
        .child(div().flex_1())
        .child(open_palette(cx))
}

fn open_palette(cx: &App) -> impl IntoElement {
    div()
        .id("open-palette")
        .debug_selector(|| "open-palette".to_string())
        .flex_none()
        .cursor_pointer()
        .button_named(labels::COMMAND_PALETTE)
        .on_click(|_, window, cx| window.dispatch_action(Box::new(ToggleCommandPalette), cx))
        .child(icon(IconName::Search, cx).size(px(12.)))
}

fn new_session(cx: &Context<Workspace>) -> impl IntoElement {
    let palette = cx.palette();
    let hover = hsla(palette.fill);
    div()
        .id("new-session")
        .button_named(labels::NEW_SESSION)
        .debug_selector(|| "new-session".to_string())
        .flex()
        .flex_none()
        .items_center()
        .gap_2()
        .mt_2()
        .h(px(32.))
        .px_3()
        .rounded(px(6.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.background))
        .text_role(TextRole::Body, cx)
        .text_color(hsla(palette.text))
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .on_click(cx.listener(|workspace, _, window, cx| workspace.new_session(window, cx)))
        .child(icon(IconName::Plus, cx).text_color(hsla(palette.text)))
        .child(div().flex_1().child(labels::NEW_SESSION))
        .child(shortcut_hint(labels::NEW_SESSION_KEYS, cx))
}

fn nav(data: &SidebarData, cx: &Context<Workspace>) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .mt(px(7.))
        .children(Page::IN_THE_NAV.map(|page| nav_item(page, data, cx)))
}

fn nav_item(page: Page, data: &SidebarData, cx: &Context<Workspace>) -> AnyElement {
    let selected = data.selection == &Selection::Page(page);
    let palette = cx.palette();
    let count = match page {
        Page::Practice if data.ready > 0 => {
            let ready = labels::practice::ready(data.ready);
            Some(("practice-count", ready, palette.muted))
        }
        Page::Repos if data.repos > 0 => {
            Some(("repos-count", data.repos.to_string(), palette.muted))
        }
        Page::Bots if data.stuck_bots > 0 => {
            let stuck = stuck(data.stuck_bots);
            Some(("stuck-bots", stuck, palette.soon))
        }
        Page::Schedules if data.failed_schedules > 0 => {
            let failed = failed(data.failed_schedules);
            Some(("failed-schedules", failed, palette.error))
        }
        _ => None,
    };
    row(page.id().into(), page.label(), selected, cx)
        .debug_selector(move || page.id().to_string())
        .on_click(
            cx.listener(move |workspace, _, _, cx| workspace.select(Selection::Page(page), cx)),
        )
        .flex()
        .items_center()
        .gap_2()
        .h(px(30.))
        .child(icon(page.icon(), cx))
        .child(div().flex_1().child(page.label()))
        .children(count.map(|(id, count, color)| {
            div()
                .debug_selector(move || id.to_string())
                .text_role(TextRole::Small, cx)
                .text_color(hsla(color))
                .child(count)
        }))
        .into_any_element()
}

fn icon(name: IconName, cx: &App) -> Icon {
    Icon::new(name)
        .size(px(ICON_SIZE))
        .text_color(hsla(cx.palette().muted))
}

fn search_field(search: &Entity<InputState>, cx: &App) -> impl IntoElement {
    let input = Input::new(search)
        .small()
        .prefix(icon(IconName::Search, cx).size(px(12.)))
        .cleanable(true)
        .text_role(TextRole::Detail, cx);
    div()
        .debug_selector(|| "session-search".to_string())
        .flex_none()
        .mt(px(14.))
        .child(Styled::h(input, px(28.)))
}

fn sessions(data: &SidebarData, cx: &Context<Workspace>) -> Vec<AnyElement> {
    if data.sessions.is_empty() {
        return vec![no_sessions_yet(cx).into_any_element()];
    }
    vec![
        search_field(data.search, cx).into_any_element(),
        session_list(data, cx).into_any_element(),
    ]
}

fn no_sessions_yet(cx: &App) -> impl IntoElement {
    let palette = cx.palette();
    div()
        .debug_selector(|| "no-sessions-yet".to_string())
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .gap(px(6.))
        .mt(px(14.))
        .p_2()
        .child(
            div()
                .text_role(TextRole::Section, cx)
                .text_color(hsla(palette.muted))
                .child(labels::SESSIONS),
        )
        .child(
            div()
                .text_role(TextRole::Label, cx)
                .text_color(hsla(palette.text))
                .child(NO_SESSIONS_YET.title),
        )
        .child(
            div()
                .text_role(TextRole::Detail, cx)
                .line_height(px(17.))
                .text_color(hsla(palette.muted))
                .child(NO_SESSIONS_YET.body),
        )
}

fn session_list(data: &SidebarData, cx: &Context<Workspace>) -> impl IntoElement {
    let list = div()
        .id("sidebar-sessions")
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .mt(px(5.))
        .overflow_y_scroll();
    let query = data.search.read(cx).value();
    let matching: Vec<&SessionSummary> = data
        .sessions
        .iter()
        .filter(|summary| matches_search(summary, &query))
        .collect();
    if matching.is_empty() {
        return list.child(empty_line(labels::NO_SESSION_MATCHES, cx));
    }
    list.children(
        GROUP_ORDER
            .into_iter()
            .filter_map(|state| group(state, &in_group(&matching, state), data, cx)),
    )
}

pub fn in_group<'a>(
    sessions: &[&'a SessionSummary],
    state: SessionState,
) -> Vec<&'a SessionSummary> {
    sessions
        .iter()
        .copied()
        .filter(|summary| summary.state == state)
        .collect()
}

fn group(
    state: SessionState,
    sessions: &[&SessionSummary],
    data: &SidebarData,
    cx: &Context<Workspace>,
) -> Option<AnyElement> {
    if sessions.is_empty() {
        return None;
    }
    let rows = sessions.iter().map(|summary| {
        let selector = group_row_id(summary);
        div()
            .debug_selector(move || selector)
            .child(session_item(summary, data, cx))
    });
    let group_selector = format!("group-{}", group_id(state));
    Some(
        div()
            .debug_selector(move || group_selector)
            .flex()
            .flex_col()
            .gap_0p5()
            .child(section_heading(group_heading(state), cx))
            .children(rows)
            .into_any_element(),
    )
}

fn session_item(
    summary: &SessionSummary,
    data: &SidebarData,
    cx: &Context<Workspace>,
) -> AnyElement {
    let is_selected = data.selection == &Selection::Session(summary.session.clone());
    let line = data.lines.get(&summary.session);
    match data.deletes.state(&summary.session) {
        Some(DeleteState::Deleting) => deleting_item(summary, cx),
        Some(DeleteState::Failed) if !is_selected => failed_item(summary, cx),
        _ if data.rename.read(cx).is_renaming(&summary.session) => {
            data.rename.clone().into_any_element()
        }
        _ => usual_item(summary, is_selected, line, data.window, cx),
    }
}

fn deleting_item(summary: &SessionSummary, cx: &Context<Workspace>) -> AnyElement {
    let id = session_element_id(summary);
    let selector = id.to_string();
    let content = div()
        .id(id)
        .flex_none()
        .px_2()
        .text_role(TextRole::Body, cx)
        .debug_selector(move || selector);
    delete_item(content, summary, DeleteState::Deleting, cx)
}

fn failed_item(summary: &SessionSummary, cx: &Context<Workspace>) -> AnyElement {
    let session = summary.session.clone();
    let id = session_element_id(summary);
    let selector = id.to_string();
    let content = with_menu(row(id, sessions::title(summary), false, cx), summary, cx)
        .debug_selector(move || selector)
        .on_click(cx.listener(move |workspace, _, window, cx| {
            workspace.show_delete_failure(&session, window, cx)
        }));
    delete_item(content, summary, DeleteState::Failed, cx)
}

fn delete_item(
    item: Stateful<Div>,
    summary: &SessionSummary,
    state: DeleteState,
    cx: &App,
) -> AnyElement {
    let color = match state {
        DeleteState::Deleting => cx.palette().faint,
        DeleteState::Failed => cx.palette().text,
    };
    item.flex()
        .flex_col()
        .gap(px(5.))
        .py_2()
        .child(
            div()
                .text_color(hsla(color))
                .truncate()
                .child(sessions::title(summary)),
        )
        .child(state_line(summary, state, cx))
        .into_any_element()
}

fn with_menu(
    item: Stateful<Div>,
    summary: &SessionSummary,
    cx: &Context<Workspace>,
) -> Stateful<Div> {
    let session = summary.session.clone();
    item.on_mouse_down(
        MouseButton::Right,
        cx.listener(move |workspace, event: &MouseDownEvent, window, cx| {
            window.prevent_default();
            workspace.open_session_menu(session.clone(), event.position, window, cx)
        }),
    )
}

fn usual_item(
    summary: &SessionSummary,
    selected: bool,
    line: Option<&StatusLine>,
    window: &Window,
    cx: &Context<Workspace>,
) -> AnyElement {
    let session = summary.session.clone();
    let id = session_element_id(summary);
    let selector = id.to_string();
    let title_role = if selected {
        TextRole::Label
    } else {
        TextRole::Body
    };
    with_menu(row(id, sessions::title(summary), selected, cx), summary, cx)
        .debug_selector(move || selector)
        .on_click(cx.listener(move |workspace, _, _, cx| {
            workspace.select(Selection::Session(session.clone()), cx)
        }))
        .flex()
        .flex_col()
        .gap_1()
        .py(px(7.))
        .child(session_title(summary, title_role, window, cx))
        .children(folder_chips(summary, cx))
        .children(line.map(|line| status_line(summary, line, cx)))
        .into_any_element()
}

fn session_title(
    summary: &SessionSummary,
    role: TextRole,
    window: &Window,
    cx: &App,
) -> impl IntoElement {
    let title = sessions::title(summary);
    let is_cut = text_width(&title, role, window, cx) > ROOM_FOR_A_TITLE;
    let selector = format!("title-of-{}", summary.session);
    let shown = div()
        .id(SharedString::from(selector.clone()))
        .debug_selector(move || selector)
        .text_role(role, cx)
        .text_color(hsla(cx.palette().text))
        .truncate()
        .child(title.clone());
    if is_cut {
        shown.tooltip(hover_text(title))
    } else {
        shown
    }
}

fn status_line(summary: &SessionSummary, line: &StatusLine, cx: &App) -> impl IntoElement {
    let palette = cx.palette();
    let (name, color) = match line.tone {
        Tone::Asking => ("asking", palette.soon),
        Tone::Failed => ("failed", palette.error),
        Tone::Working => ("working", palette.tako_blue_text),
        Tone::Quiet => ("quiet", palette.muted),
        Tone::Ready => ("ready", palette.success),
        Tone::Past => ("past", palette.muted),
    };
    let color = hsla(color);
    let selector = format!("{name}-{}", summary.session);
    div()
        .debug_selector(move || selector)
        .flex()
        .items_center()
        .gap_1p5()
        .text_role(TextRole::Small, cx)
        .text_color(color)
        .when(line.tone != Tone::Past, |row| {
            row.child(div().flex_none().size(px(6.)).rounded_full().bg(color))
        })
        .child(div().truncate().child(line.text.clone()))
}

pub fn folder_chips(summary: &SessionSummary, cx: &App) -> Option<Div> {
    let chips: Vec<_> = summary
        .your_folders()
        .map(|folder| folder_chip(folder, cx))
        .collect();
    let selector = format!("session-folders-{}", summary.session);
    (!chips.is_empty()).then(|| {
        div()
            .debug_selector(move || selector)
            .flex()
            .gap_1()
            .overflow_hidden()
            .children(chips)
    })
}

fn folder_chip(folder: &Path, cx: &App) -> impl IntoElement {
    let palette = cx.palette();
    let folder = folder.display().to_string();
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap_1()
        .h(px(18.))
        .pl(px(3.))
        .pr_1p5()
        .rounded(px(4.))
        .bg(hsla(palette.fill))
        .child(repo_badge(&folder, BadgeSize::Small, cx))
        .child(
            div()
                .text_role(TextRole::Small, cx)
                .text_color(hsla(palette.label))
                .child(repo_name(&folder).to_string()),
        )
}

fn row(id: SharedString, name: impl Into<SharedString>, selected: bool, cx: &App) -> Stateful<Div> {
    let palette = cx.palette();
    let hover = hsla(palette.nav_highlight);
    let row = div()
        .id(id)
        .button_named(name)
        .aria_selected(selected)
        .flex_none()
        .px_2()
        .rounded(px(6.))
        .text_role(TextRole::Body, cx)
        .cursor_pointer()
        .hover(move |style| style.bg(hover));
    if selected {
        row.bg(hsla(palette.nav_highlight))
            .text_color(hsla(palette.text))
    } else {
        row
    }
}

fn section_heading(label: &'static str, cx: &App) -> impl IntoElement {
    div()
        .px_2()
        .pt_2()
        .pb_1()
        .text_role(TextRole::Section, cx)
        .text_color(hsla(cx.palette().muted))
        .child(label)
}

fn empty_line(text: &'static str, cx: &App) -> impl IntoElement {
    div()
        .px_2()
        .pt_2()
        .text_role(TextRole::Body, cx)
        .text_color(hsla(cx.palette().muted))
        .child(text)
}

fn footer(data: &SidebarData, cx: &Context<Workspace>) -> impl IntoElement {
    let palette = cx.palette();
    let gear = if data.selection == &Selection::Settings {
        palette.text
    } else {
        palette.muted
    };
    let settings = div()
        .id("open-settings")
        .debug_selector(|| "open-settings".to_string())
        .flex_none()
        .on_click(|_, _, cx| shell::open_settings(cx))
        .child(
            Icon::new(IconName::Settings)
                .size(px(12.))
                .text_color(hsla(gear)),
        );
    let shows_progress = data.selection == &Selection::Page(Page::Progress);
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap_2()
        .h(px(36.))
        .px_2()
        .rounded(px(6.))
        .when(shows_progress, |footer| {
            footer.bg(hsla(palette.nav_highlight))
        })
        .child(your_progress(data.arms, cx))
        .child(text_button(settings, settings_page::labels::SETTINGS, cx))
}

fn your_progress(arms: u32, cx: &Context<Workspace>) -> Stateful<Div> {
    let palette = cx.palette();
    let opens = Page::Progress;
    let you = div().id(opens.id()).cursor_pointer();
    text_button(you, labels::your(opens.label()), cx)
        .debug_selector(move || opens.id().to_string())
        .flex()
        .flex_1()
        .min_w_0()
        .items_center()
        .gap_2()
        .on_click(
            cx.listener(move |workspace, _, _, cx| workspace.select(Selection::Page(opens), cx)),
        )
        .child(
            div()
                .flex_none()
                .size(px(20.))
                .rounded_full()
                .bg(hsla(palette.border)),
        )
        .child(
            div()
                .flex_1()
                .text_role(TextRole::Body, cx)
                .text_color(hsla(palette.text))
                .child(labels::YOU),
        )
        .child(
            div()
                .debug_selector(|| "arms-working".to_string())
                .text_role(TextRole::Small, cx)
                .text_color(hsla(palette.muted))
                .child(arms_working(arms)),
        )
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    use tako_protocol::types::{SessionId, SessionTitle};

    fn summary(folders: &[&str]) -> SessionSummary {
        SessionSummary {
            session: SessionId("s".to_string()),
            title: SessionTitle::default(),
            folders: folders.iter().map(PathBuf::from).collect(),
            scratch: None,
            state: SessionState::Done,
            waits_for: None,
            pull_requests_ended: None,
        }
    }

    fn in_state(id: &str, state: SessionState) -> SessionSummary {
        SessionSummary {
            session: SessionId(id.to_string()),
            title: SessionTitle::default(),
            folders: Vec::new(),
            scratch: None,
            state,
            waits_for: None,
            pull_requests_ended: None,
        }
    }

    #[test]
    fn each_group_holds_only_its_state_in_list_order() {
        let sessions = [
            in_state("a", SessionState::Done),
            in_state("b", SessionState::Running),
            in_state("c", SessionState::NeedsYou),
            in_state("d", SessionState::Running),
        ];
        let all: Vec<&SessionSummary> = sessions.iter().collect();
        let names = |state| -> Vec<String> {
            in_group(&all, state)
                .iter()
                .map(|summary| summary.session.0.clone())
                .collect()
        };
        assert_eq!(names(SessionState::NeedsYou), ["c"]);
        assert_eq!(names(SessionState::Running), ["b", "d"]);
        assert_eq!(names(SessionState::Done), ["a"]);
    }

    #[test]
    fn a_row_id_names_its_group() {
        assert_eq!(
            group_row_id(&in_state("api", SessionState::NeedsYou)),
            "needs-you-api"
        );
        assert_eq!(
            group_row_id(&in_state("api", SessionState::Running)),
            "running-api"
        );
        assert_eq!(
            group_row_id(&in_state("api", SessionState::Done)),
            "done-api"
        );
    }

    #[test]
    fn an_empty_search_matches_every_session() {
        assert!(matches_search(&summary(&["/work/api"]), ""));
        assert!(matches_search(&summary(&["/work/api"]), "  "));
    }

    #[test]
    fn the_search_matches_part_of_the_title_in_any_case() {
        let session = summary(&["/work/sync-service", "/work/web"]);
        assert!(matches_search(&session, "SYNC"));
        assert!(matches_search(&session, "web"));
        assert!(!matches_search(&session, "api"));
    }
}
