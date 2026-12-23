use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Div, ElementId, FontFeatures, InteractiveElement, IntoElement, ListAlignment,
    ListState, ParentElement, Pixels, SharedString, Stateful, StatefulInteractiveElement, Styled,
    canvas, div, list, px,
};
use gpui_component::scroll::{Scrollbar, ScrollbarMode};
use tako_protocol::trust::{DiffLine, LineChange};

use super::question::{File, Note};
use crate::labels;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const LINE_HEIGHT: Pixels = px(19.);
const PATH_LINE_HEIGHT: Pixels = px(16.);
const LINES_IN_VIEW: f32 = 10.;
const MARK_WIDTH: Pixels = px(13.2);
const LINES_AROUND_THE_VIEW: Pixels = px(200.);
const SHORTEST_THUMB: Pixels = px(36.);
const SCROLL_BAR_WIDTH: Pixels = px(5.);

#[derive(Clone)]
pub struct Opened {
    lines: Rc<Vec<DiffLine>>,
    list: ListState,
    guessed_at_width: Rc<Cell<Pixels>>,
}

impl Opened {
    pub fn new(lines: Vec<DiffLine>) -> Opened {
        Opened {
            list: ListState::new(lines.len(), ListAlignment::Top, LINES_AROUND_THE_VIEW),
            lines: Rc::new(lines),
            guessed_at_width: Rc::default(),
        }
    }

    fn guess_the_heights_of_lines_not_drawn_yet(&self) {
        let width = self.list.viewport_bounds().size.width;
        if self.guessed_at_width.replace(width) != width {
            let _ = self.list.clone().with_uniform_item_height(LINE_HEIGHT);
        }
    }

    #[cfg(test)]
    pub fn line_count(&self) -> usize {
        self.lines.len()
    }

    #[cfg(test)]
    pub fn first_in_view(&self) -> usize {
        self.list.logical_scroll_top().item_ix
    }
}

pub fn file_box(
    file: &File,
    opened: Option<&Opened>,
    id: ElementId,
    on_toggle: impl Fn(&mut App) + 'static,
    cx: &App,
) -> Div {
    let palette = cx.palette();
    let path = file.path.display().to_string();
    let name = format!("trust-file-{path}");
    let folds = file.hidden_lines() > 0;
    div()
        .debug_selector(move || name)
        .flex()
        .flex_col()
        .flex_none()
        .w_full()
        .overflow_hidden()
        .rounded(px(8.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.background))
        .child(head(file, path.clone(), cx))
        .children(file.warnings.iter().map(|text| warning(text.clone(), cx)))
        .child(match opened {
            Some(opened) => every_line(opened, file.text.has_marks(), id.clone(), cx),
            None => first_lines(file, cx),
        })
        .children(folds.then(|| foot(file, opened.is_some(), &path, id, on_toggle, cx)))
}

fn head(file: &File, path: String, cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .items_start()
        .gap_2()
        .px_3()
        .py_2()
        .bg(hsla(palette.subtle))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_role(TextRole::Mono, cx)
                .text_color(hsla(palette.text))
                .child(path),
        )
        .children(note(file, cx))
}

fn note(file: &File, cx: &App) -> Option<Div> {
    let palette = cx.palette();
    let (text, color, role) = match file.note {
        Note::Lines(_) if file.hidden_lines() == 0 => return None,
        Note::Lines(lines) => (labels::line_count(lines), palette.muted, TextRole::Small),
        Note::New => (
            labels::NEW_FILE.to_string(),
            palette.success,
            TextRole::Small,
        ),
        Note::Removed => (
            labels::REMOVED_FILE.to_string(),
            palette.error,
            TextRole::Small,
        ),
        Note::Counts { added, removed } => (
            format!(
                "{} {}",
                labels::added_lines(added),
                labels::removed_lines(removed)
            ),
            palette.muted,
            TextRole::MonoSmall,
        ),
    };
    Some(
        div()
            .flex_none()
            .text_role(role, cx)
            .line_height(PATH_LINE_HEIGHT)
            .text_color(hsla(color))
            .child(text),
    )
}

fn warning(text: String, cx: &App) -> Div {
    div()
        .debug_selector(|| "trust-warning".to_string())
        .px_3()
        .pt_2()
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(cx.palette().soon))
        .child(text)
}

fn first_lines(file: &File, cx: &App) -> AnyElement {
    let has_marks = file.text.has_marks();
    div()
        .flex()
        .flex_col()
        .py_2()
        .children(
            file.text
                .lines()
                .iter()
                .map(|line| code_line(line, has_marks, cx)),
        )
        .into_any_element()
}

fn every_line(opened: &Opened, has_marks: bool, id: ElementId, cx: &App) -> AnyElement {
    let thumb = hsla(cx.palette().border_strong);
    let lines = opened.lines.clone();
    let text = list(opened.list.clone(), move |index, _, cx| {
        lines
            .get(index)
            .map(|line| code_line(line, has_marks, cx).into_any_element())
            .unwrap_or_else(|| div().into_any_element())
    })
    .size_full();
    let guesses = opened.clone();
    let heights = canvas(
        move |_, _, _| guesses.guess_the_heights_of_lines_not_drawn_yet(),
        |_, _, _, _| {},
    )
    .absolute();
    let scroll_bar = Scrollbar::vertical(&opened.list)
        .id((id, "scroll-bar"))
        .viewport_from_layout()
        .mode(ScrollbarMode::Always)
        .styles(|styles| {
            let track = gpui::transparent_black();
            styles
                .track(|style| style.width(SCROLL_BAR_WIDTH).bg(track))
                .track_hover(|style| style.bg(track))
                .track_active(|style| style.bg(track))
                .thumb(|style| {
                    style
                        .bg(thumb)
                        .width(SCROLL_BAR_WIDTH)
                        .inset(px(0.))
                        .min_length(SHORTEST_THUMB)
                        .radius(SCROLL_BAR_WIDTH / 2.)
                })
                .thumb_hover(|style| style.bg(thumb))
                .thumb_active(|style| style.bg(thumb))
        });
    div()
        .debug_selector(|| "trust-every-line".to_string())
        .relative()
        .py_2()
        .child(
            div()
                .h(LINE_HEIGHT * LINES_IN_VIEW)
                .on_scroll(|_, _, cx| cx.stop_propagation())
                .child(text)
                .child(heights),
        )
        .child(
            div()
                .absolute()
                .top(px(6.))
                .bottom(px(6.))
                .right(px(4.))
                .w(SCROLL_BAR_WIDTH)
                .child(scroll_bar),
        )
        .into_any_element()
}

fn code_line(line: &DiffLine, has_marks: bool, cx: &App) -> Div {
    let palette = cx.palette();
    let (mark, fill, color) = match line.change {
        LineChange::Same if has_marks => ("", None, palette.text),
        LineChange::Same => ("", None, palette.text_soft),
        LineChange::Added => ("+", Some(palette.success_box), palette.success),
        LineChange::Removed => ("−", Some(palette.error_box), palette.error),
    };
    let row = div()
        .flex()
        .flex_none()
        .w_full()
        .min_h(LINE_HEIGHT)
        .px_3()
        .text_role(TextRole::MonoSmall, cx)
        .line_height(LINE_HEIGHT)
        .font_features(FontFeatures::disable_ligatures())
        .text_color(hsla(color))
        .children(has_marks.then(|| div().flex_none().w(MARK_WIDTH).child(mark)))
        .child(div().flex_1().min_w_0().child(line.text.clone()));
    match fill {
        Some(fill) => row.bg(hsla(fill)),
        None => row,
    }
}

fn foot(
    file: &File,
    is_open: bool,
    path: &str,
    id: ElementId,
    on_toggle: impl Fn(&mut App) + 'static,
    cx: &App,
) -> Div {
    let palette = cx.palette();
    let hint = if is_open {
        labels::SCROLL_TO_READ.to_string()
    } else {
        labels::more_lines(file.hidden_lines())
    };
    div()
        .flex()
        .items_center()
        .gap_2()
        .px_3()
        .py_2()
        .bg(hsla(palette.subtle))
        .child(
            div()
                .flex_1()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.muted))
                .child(hint),
        )
        .child(toggle(is_open, path, id, on_toggle, cx))
}

fn toggle(
    is_open: bool,
    path: &str,
    id: ElementId,
    on_toggle: impl Fn(&mut App) + 'static,
    cx: &App,
) -> Stateful<Div> {
    let selector = format!("show-all-{path}");
    let label = if is_open {
        labels::SHOW_LESS
    } else {
        labels::SHOW_ALL
    };
    div()
        .id((id, "show-all"))
        .debug_selector(move || selector)
        .flex_none()
        .cursor_pointer()
        .text_role(TextRole::Button, cx)
        .text_color(hsla(cx.palette().tako_blue_text))
        .child(SharedString::from(label))
        .on_click(move |_, _, cx| on_toggle(cx))
}
