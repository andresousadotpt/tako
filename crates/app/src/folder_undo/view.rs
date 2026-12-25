use std::path::Path;

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div, px,
};
use tako_terminal::visible;

use super::{Asked, Question, UndoControls};
use crate::labels::undo::{
    CLOSE, KEEP_IT, KEEP_THEM, REDO, UNDO, UNDO_ALL, lose, more_files, question, you_changed,
};
use crate::parts::button::{ButtonKind, button};
use crate::parts::error_line::error_box;
use crate::pull_requests::draw::{blue_text, buttons, main_button, other_button};
use crate::story_view::StoryView;
use crate::text_width::text_width;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const SPACE_BEFORE_UNDO: f32 = 22.;
const TALLEST_LIST: f32 = 120.;
const ESCAPE: &str = "escape";

pub fn width_of_undo(window: &Window, cx: &App) -> f32 {
    SPACE_BEFORE_UNDO + text_width(UNDO, TextRole::Button, window, cx)
}

impl UndoControls<'_> {
    pub fn acts(
        &self,
        act: impl Fn(&mut StoryView, &mut Context<StoryView>) + 'static,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let view = self.view.clone();
        move |_, _, cx| {
            cx.stop_propagation();
            view.update(cx, |view, cx| act(view, cx)).ok();
        }
    }

    pub fn undo_all(&self, folder: &Path, cx: &App) -> AnyElement {
        let asked = Asked {
            folder: folder.to_path_buf(),
            path: None,
        };
        self.outlined("undo-all", UNDO_ALL, self.can_undo, cx, move |view, cx| {
            view.undo(asked.clone(), cx);
        })
    }

    pub fn redo(&self, folder: &Path, cx: &App) -> AnyElement {
        let folder = folder.to_path_buf();
        self.outlined("redo", REDO, self.can_undo, cx, move |view, cx| {
            view.redo(&folder, cx);
        })
    }

    pub fn outlined(
        &self,
        id: &'static str,
        label: &'static str,
        is_free: bool,
        cx: &App,
        act: impl Fn(&mut StoryView, &mut Context<StoryView>) + 'static,
    ) -> AnyElement {
        if !is_free {
            return waits(id, label, cx);
        }
        other_button(id, label, cx)
            .on_click(self.acts(act))
            .into_any_element()
    }

    pub fn undo_file(&self, folder: &Path, path: &str, cx: &App) -> Div {
        let key = folder.join(path).display().to_string();
        let space = div().flex_none().pl(px(SPACE_BEFORE_UNDO - 8.));
        if !self.can_undo {
            let waits = div()
                .debug_selector(move || format!("undo-waits-{key}"))
                .text_role(TextRole::Button, cx)
                .text_color(hsla(cx.palette().faint))
                .child(UNDO);
            return space.child(waits);
        }
        let asked = Asked {
            folder: folder.to_path_buf(),
            path: Some(path.to_string()),
        };
        let undo = blue_text(format!("undo-{key}"), UNDO, cx)
            .on_click(self.acts(move |view, cx| view.undo(asked.clone(), cx)));
        space.child(undo)
    }

    pub(super) fn card(&self, asks: &Question, cx: &App) -> AnyElement {
        let palette = cx.palette();
        let path = asks.asked.path.as_deref();
        let is_one = asks.yours.count() == 1;
        let keep = if is_one { KEEP_IT } else { KEEP_THEM };
        let keeps_only = path.is_some();
        let keep = if keeps_only || self.can_undo {
            main_button("keep-yours", keep, cx)
                .on_click(self.acts(StoryView::keep_yours))
                .into_any_element()
        } else {
            waits("keep-yours", keep, cx)
        };
        let lose = lose(&asks.yours);
        let lose = if self.can_undo {
            other_button("lose-yours", lose, cx)
                .text_color(hsla(palette.error))
                .on_click(self.acts(StoryView::lose_yours))
                .into_any_element()
        } else {
            waits("lose-yours", lose, cx)
        };
        let more = asks.yours.more_files;
        let view = self.view.clone();
        let card = div()
            .id("undo-question")
            .debug_selector(|| "undo-question".to_string())
            .flex()
            .flex_col()
            .gap(px(8.))
            .p(px(14.))
            .rounded(px(6.))
            .border_1()
            .border_color(hsla(palette.border))
            .bg(hsla(palette.background))
            .on_key_down(move |event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == ESCAPE {
                    cx.stop_propagation();
                    view.update(cx, StoryView::close_undo_question).ok();
                }
            })
            .child(
                div()
                    .text_role(TextRole::Label, cx)
                    .text_color(hsla(palette.text))
                    .child(question(path)),
            )
            .child(
                div()
                    .text_role(TextRole::Detail, cx)
                    .text_color(hsla(palette.muted))
                    .child(you_changed(&asks.yours, path)),
            )
            .child(self.files(asks, cx))
            .children((more > 0).then(|| {
                div()
                    .text_role(TextRole::Detail, cx)
                    .text_color(hsla(palette.muted))
                    .child(more_files(more))
            }))
            .child(buttons().pt(px(8.)).child(keep).child(lose));
        let card = match &self.undo.focus {
            Some(focus) => card.track_focus(focus),
            None => card,
        };
        under_the_bar(cx).child(card).into_any_element()
    }

    fn files(&self, asks: &Question, cx: &App) -> Stateful<Div> {
        let rows = asks.yours.files.iter();
        div()
            .id("your-changed-files")
            .debug_selector(|| "your-changed-files".to_string())
            .flex()
            .flex_col()
            .gap(px(4.))
            .max_h(px(TALLEST_LIST))
            .overflow_y_scroll()
            .text_role(TextRole::Mono, cx)
            .text_color(hsla(cx.palette().text))
            .children(rows.map(|path| div().flex_none().truncate().child(visible(path))))
    }

    pub(super) fn problem_box(&self, lines: &[String], cx: &App) -> AnyElement {
        let text = div()
            .debug_selector(|| "undo-problem".to_string())
            .flex()
            .flex_col()
            .gap(px(4.))
            .children(lines.iter().map(|line| div().child(line.clone())));
        let close = button("close-undo-problem", CLOSE, ButtonKind::Secondary, cx)
            .debug_selector(|| "close-undo-problem".to_string())
            .on_click(self.acts(StoryView::close_undo_problem));
        let shown = error_box(text, vec![close], cx);
        under_the_bar(cx).child(shown).into_any_element()
    }
}

pub fn waits(id: &'static str, label: impl Into<SharedString>, cx: &App) -> AnyElement {
    button(id, label, ButtonKind::Waiting, cx)
        .debug_selector(move || format!("{id}-waits"))
        .into_any_element()
}

fn under_the_bar(cx: &App) -> Div {
    div()
        .flex_none()
        .px_4()
        .py(px(12.))
        .border_b_1()
        .border_color(hsla(cx.palette().border))
}
