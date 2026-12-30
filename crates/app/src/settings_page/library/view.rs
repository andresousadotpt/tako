use std::path::Path;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Context, Div, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div, px, relative,
};
use gpui_component::input::Input;
use gpui_component::{Icon, Sizable};
use gpui_kit_assets::IconName;
use tako_protocol::index::{CodeHit, RootState};
use tako_terminal::visible;

use super::{CantLink, Found, KnowledgeLibrary, library_key};
use crate::link_state::LinkState;
use crate::parts::button::{ButtonKind, button, text_button};
use crate::parts::error_line::{ASK_AN_AGENT, error_box};
use crate::settings_page::labels::meaning::BY_MEANING;
use crate::settings_page::labels::{library as labels, not_saved};
use crate::settings_page::library::folders::{self, Linked};
use crate::settings_page::library::meaning::meaning_key;
use crate::settings_page::parts::{card, quiet_text};
use crate::settings_page::sections::Section;
use crate::theme::palette::Color;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const FILE_ROW: &str = "library-file";
const ROW_HEIGHT: f32 = 38.;
const BAR: f32 = 4.;

impl KnowledgeLibrary {
    pub(super) fn can_change(&self, cx: &Context<KnowledgeLibrary>) -> bool {
        let connection = self.connection.read(cx);
        connection.state() == LinkState::Connected
            && connection.settings_arrived()
            && connection.settings_file_error().is_none()
    }

    fn heading(&self, cx: &Context<KnowledgeLibrary>) -> Div {
        let link = |kind| {
            button("link-folder", labels::LINK, kind, cx)
                .debug_selector(|| "link-folder".to_string())
        };
        let link = if self.can_change(cx) {
            link(ButtonKind::Secondary)
                .on_click(cx.listener(|library, _, _, cx| library.pick_folders(cx)))
        } else {
            link(ButtonKind::Disabled)
        };
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_role(TextRole::SectionTitle, cx)
                    .text_color(hsla(cx.palette().text))
                    .child(Section::KnowledgeLibrary.label()),
            )
            .child(link)
    }

    fn search_field(&self, cx: &App) -> Div {
        let icon = Icon::new(IconName::Search)
            .size(px(12.))
            .text_color(hsla(cx.palette().muted));
        let input = Input::new(&self.search)
            .small()
            .prefix(icon)
            .cleanable(true)
            .text_role(TextRole::Body, cx);
        div()
            .debug_selector(|| "library-search".to_string())
            .child(Styled::h(input, px(34.)))
    }

    fn cant_link_box(&self, cx: &Context<KnowledgeLibrary>) -> Option<Div> {
        let (title, why) = match self.cant_link.as_ref()? {
            CantLink::TooBig { folder, why } => {
                (labels::cant_link(&visible(folder)), why.why().to_string())
            }
            CantLink::NoPicker(reason) => (labels::cant_open_the_picker(reason), String::new()),
        };
        let again = button(
            "pick-another-folder",
            labels::PICK_ANOTHER_FOLDER,
            ButtonKind::Primary,
            cx,
        )
        .debug_selector(|| "pick-another-folder".to_string())
        .on_click(cx.listener(|library, _, _, cx| library.pick_folders(cx)));
        let text = title_and_why(title, why, cx);
        Some(error_box(text, vec![again], cx).debug_selector(|| "cant-link".to_string()))
    }

    fn folder_row(
        &self,
        place: usize,
        linked: &Linked,
        window: &mut Window,
        cx: &mut Context<KnowledgeLibrary>,
    ) -> AnyElement {
        let is_under_the_mouse = self.under_the_mouse.as_ref() == Some(&linked.written);
        let unlink = self
            .can_change(cx)
            .then(|| self.unlink_button(linked, is_under_the_mouse, window, cx));
        let palette = cx.palette();
        let status = self.status_of(linked);
        let done = status.map_or(0., |status| {
            status.files as f32 / status.total.max(1) as f32
        });
        let (state, color) = match status.map(|status| (status.state, status.files)) {
            Some((RootState::Ready, files)) => (labels::indexed(files), palette.success),
            Some((RootState::Stopped, _)) => (labels::STOPPED.to_string(), palette.error),
            Some((RootState::Indexing, _)) | None => {
                (labels::indexing(done), palette.tako_blue_text)
            }
        };
        let is_indexing = status.is_none_or(|status| status.state == RootState::Indexing);
        let why = status.and_then(|status| status.error.clone());
        let name = linked.name.clone();
        let written = linked.written.clone();
        let line = div()
            .relative()
            .flex()
            .items_center()
            .gap(px(9.))
            .h(px(ROW_HEIGHT))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_role(TextRole::Button, cx)
                    .text_color(hsla(palette.text))
                    .child(linked.name.clone()),
            )
            .child(small(state, color, cx))
            .children(unlink);
        let row = div()
            .id(("library-folder", place))
            .debug_selector(move || format!("library-folder-{name}"))
            .px(px(14.))
            .on_hover(cx.listener(move |library, is_over: &bool, _, cx| {
                library.note_the_mouse(&written, *is_over, cx)
            }))
            .when(is_under_the_mouse, |row| row.bg(hsla(palette.fill)))
            .child(line)
            .children(is_indexing.then(|| bar(done, cx)))
            .children(why.map(|why| {
                div()
                    .mt(px(-8.))
                    .pb(px(11.))
                    .text_role(TextRole::Detail, cx)
                    .text_color(hsla(palette.error))
                    .child(visible(&why))
            }));
        round_in_the_card(row, place, self.linked.len()).into_any_element()
    }

    fn unlink_button(
        &self,
        linked: &Linked,
        is_under_the_mouse: bool,
        window: &mut Window,
        cx: &mut Context<KnowledgeLibrary>,
    ) -> Stateful<Div> {
        let id = SharedString::from(format!("unlink-{}", linked.name));
        let focus = window
            .use_keyed_state(id.clone(), cx, |_, cx| cx.focus_handle())
            .read(cx)
            .clone()
            .tab_index(0)
            .tab_stop(true);
        let has_the_keyboard = focus.is_focused(window) && window.last_input_was_keyboard();
        let written = linked.written.clone();
        let unlink = button(id.clone(), labels::UNLINK, ButtonKind::Secondary, cx)
            .track_focus(&focus)
            .on_click(cx.listener(move |library, _, _, cx| library.unlink(&written, cx)));
        if is_under_the_mouse || has_the_keyboard {
            unlink.debug_selector(move || id.to_string()).mr(px(-4.))
        } else {
            unlink.absolute().right_0().opacity(0.)
        }
    }

    fn folders(&self, window: &mut Window, cx: &mut Context<KnowledgeLibrary>) -> Div {
        if self.written.is_empty() {
            return nothing_linked(cx);
        }
        let rows: Vec<AnyElement> = self
            .linked
            .iter()
            .enumerate()
            .map(|(place, linked)| self.folder_row(place, linked, window, cx))
            .collect();
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(card(rows, cx))
            .children(self.stopped_box(cx))
            .children(self.meaning_panel(cx))
    }

    fn stopped_box(&self, cx: &Context<KnowledgeLibrary>) -> Option<Div> {
        let count = self.stopped().len();
        if count == 0 {
            return None;
        }
        let text = title_and_why(
            labels::folders_stopped(count),
            labels::SEARCH_STILL_FINDS.to_string(),
            cx,
        )
        .children(self.ask_error.clone());
        let ask = ask_button(cx)
            .on_click(cx.listener(|library, _, _, cx| library.ask_about_the_stopped(cx)));
        Some(error_box(text, vec![ask], cx).debug_selector(|| "folders-stopped".to_string()))
    }

    fn results(&self, found: &Found, cx: &Context<KnowledgeLibrary>) -> Div {
        match &found.files {
            Err(reason) => {
                let text = title_and_why(
                    labels::SEARCH_FAILED.to_string(),
                    labels::REBUILD_IS_IN_PRIVACY.to_string(),
                    cx,
                )
                .children(self.ask_error.clone());
                let reason = reason.clone();
                let ask = ask_button(cx).on_click(cx.listener(move |library, _, _, cx| {
                    library.ask_about_the_search(reason.clone(), cx)
                }));
                error_box(text, vec![ask], cx)
                    .debug_selector(|| "library-search-failed".to_string())
            }
            Ok(files) if files.is_empty() && found.by_meaning.is_empty() => {
                let indexing = labels::still_indexing(&self.still_indexing());
                div()
                    .debug_selector(|| "nothing-in-the-library".to_string())
                    .flex()
                    .flex_col()
                    .gap(px(5.))
                    .pt(px(6.))
                    .text_color(hsla(cx.palette().muted))
                    .child(
                        div()
                            .text_role(TextRole::Body, cx)
                            .child(labels::nothing_matches(&found.query)),
                    )
                    .children(indexing.map(|text| quiet_text(text, cx)))
            }
            Ok(files) => div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .children((!files.is_empty()).then(|| self.files_card(0, files, cx)))
                .children((!found.by_meaning.is_empty()).then(|| {
                    div()
                        .debug_selector(|| "found-by-meaning".to_string())
                        .text_role(TextRole::Button, cx)
                        .text_color(hsla(cx.palette().muted))
                        .child(BY_MEANING)
                }))
                .children(
                    (!found.by_meaning.is_empty())
                        .then(|| self.files_card(files.len(), &found.by_meaning, cx)),
                ),
        }
    }

    fn files_card(&self, first: usize, files: &[CodeHit], cx: &Context<KnowledgeLibrary>) -> Div {
        let rows = files.iter().enumerate().map(|(place, hit)| {
            let row = self.file_row(first + place, hit, cx);
            round_in_the_card(row, place, files.len()).into_any_element()
        });
        card(rows, cx)
    }

    fn file_row(
        &self,
        place: usize,
        hit: &CodeHit,
        cx: &Context<KnowledgeLibrary>,
    ) -> Stateful<Div> {
        let palette = cx.palette();
        let folder = folders::holds(&self.linked, &hit.path);
        let inside = folder
            .and_then(|folder| hit.path.strip_prefix(&folder.path).ok())
            .unwrap_or(&hit.path);
        let path = hit.path.clone();
        let fill = hsla(palette.fill);
        let active = hsla(palette.active);
        let show = div()
            .flex_none()
            .invisible()
            .group_hover(FILE_ROW, |link| link.visible())
            .child(small(
                labels::SHOW_IN_FINDER.to_string(),
                palette.tako_blue_text,
                cx,
            ));
        let first_line = div()
            .flex()
            .items_center()
            .gap_4()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_role(TextRole::MonoSmall, cx)
                    .text_color(hsla(palette.tako_blue_text))
                    .child(place_of(inside, hit.line)),
            )
            .child(show);
        let text = hit.text.as_deref().map(visible).unwrap_or_default();
        let row = div()
            .id(("library-file", place))
            .group(FILE_ROW)
            .debug_selector(move || format!("library-file-{place}"))
            .flex()
            .flex_col()
            .gap(px(4.))
            .px(px(14.))
            .py(px(12.))
            .border_1()
            .border_color(gpui::transparent_black())
            .child(first_line)
            .child(
                div()
                    .truncate()
                    .text_role(TextRole::Detail, cx)
                    .text_color(hsla(palette.text_soft))
                    .child(text),
            )
            .children(folder.map(|folder| {
                div()
                    .text_role(TextRole::Small, cx)
                    .text_color(hsla(palette.muted))
                    .child(folder.name.clone())
            }));
        text_button(row, place_of(inside, hit.line), cx)
            .rounded_none()
            .hover(move |row| row.bg(fill))
            .focus_visible(move |row| row.border_color(active))
            .on_click(move |_, _, cx| cx.reveal_path(&path))
    }
}

fn round_in_the_card(row: Stateful<Div>, place: usize, count: usize) -> Stateful<Div> {
    row.when(place == 0, |row| row.rounded_t(px(9.)))
        .when(place + 1 == count, |row| row.rounded_b(px(9.)))
}

fn place_of(file: &Path, line: Option<u32>) -> String {
    let file = visible(&file.display().to_string());
    match line {
        Some(line) => format!("{file}:{line}"),
        None => file,
    }
}

pub(super) fn small(text: String, color: Color, cx: &App) -> Div {
    div()
        .flex_none()
        .text_role(TextRole::Detail, cx)
        .text_size(px(11.5))
        .text_color(hsla(color))
        .child(text)
}

pub(super) fn bar(done: f32, cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .mt(px(-6.))
        .mb(px(12.))
        .h(px(BAR))
        .rounded_full()
        .bg(hsla(palette.border))
        .child(
            div()
                .h_full()
                .w(relative(done.min(1.)))
                .rounded_full()
                .bg(hsla(palette.tako_blue)),
        )
}

pub(super) fn title_and_why(title: String, why: String, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(3.))
        .child(div().text_role(TextRole::Button, cx).child(title))
        .when(!why.is_empty(), |text| text.child(why))
}

fn ask_button(cx: &App) -> Stateful<Div> {
    button(
        "ask-about-the-library",
        ASK_AN_AGENT,
        ButtonKind::Primary,
        cx,
    )
    .debug_selector(|| "ask-about-the-library".to_string())
}

fn nothing_linked(cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .debug_selector(|| "nothing-linked".to_string())
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .h(px(92.))
        .rounded(px(10.))
        .border_1()
        .border_color(hsla(palette.border))
        .child(
            div()
                .text_role(TextRole::Label, cx)
                .text_color(hsla(palette.text))
                .child(labels::NOTHING_LINKED),
        )
        .child(quiet_text(labels::WHAT_TO_LINK, cx))
}

impl Render for KnowledgeLibrary {
    fn render(
        &mut self,
        window: &mut Window,
        cx: &mut Context<KnowledgeLibrary>,
    ) -> impl IntoElement {
        let shown = self
            .found
            .as_ref()
            .filter(|_| !self.written.is_empty())
            .map(|found| self.results(found, cx));
        let shown = shown.unwrap_or_else(|| self.folders(window, cx));
        let connection = self.connection.read(cx);
        let not_saved = connection
            .why_not_saved(&library_key())
            .or_else(|| connection.why_not_saved(&meaning_key()))
            .map(not_saved);
        let end = self.found.is_none().then(|| {
            quiet_text(labels::ARMS_SEARCH_IT_FIRST, cx)
                .mt(px(2.))
                .text_size(px(11.5))
        });
        div()
            .debug_selector(|| "knowledge-library".to_string())
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(self.heading(cx))
            .children(self.cant_link_box(cx))
            .children((!self.written.is_empty()).then(|| self.search_field(cx)))
            .child(shown)
            .children(not_saved.map(|reason| {
                div()
                    .debug_selector(|| "library-not-saved".to_string())
                    .text_role(TextRole::Detail, cx)
                    .text_color(hsla(cx.palette().error))
                    .child(reason)
            }))
            .children(end)
    }
}
