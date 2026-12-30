use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, Div, InteractiveElement, IntoElement, ParentElement, SharedString,
    Stateful, StatefulInteractiveElement, Styled, WeakEntity, Window, div, px,
};
use tako_protocol::diff::NoText;

use crate::labels;
use crate::parts::button::{ButtonKind, button, text_button};
use crate::parts::error_band::{ErrorBand, PATH_INDENT, error_band};
use crate::parts::error_line::ask_button;
use crate::story_files::FileContent;
use crate::story_list::StoryFile;
use crate::story_view::StoryView;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const HEIGHT: f32 = 40.;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Body {
    Loading,
    NoLines(SharedString),
    TooBig,
    Failed(SharedString),
    Gone { is_plain: bool },
}

impl Body {
    pub fn of(file: &StoryFile, content: Option<&FileContent>) -> Option<Body> {
        match content {
            None => Some(Body::Loading),
            Some(FileContent::Failed(failure)) => {
                Some(Body::Failed(failure.message.clone().into()))
            }
            Some(FileContent::NoText(NoText::TooBig)) if file.is_on_disk => Some(Body::TooBig),
            Some(FileContent::NoText(reason)) => {
                Some(Body::NoLines(labels::no_text(*reason).into()))
            }
            Some(FileContent::Text(text)) if text.rows.is_empty() => {
                let old_path = file.changed.old_path.as_deref();
                let why = labels::no_lines(old_path, text.modes.as_ref(), text.no_lines);
                Some(Body::NoLines(why.into()))
            }
            Some(FileContent::Text(_)) => None,
        }
    }
}

pub fn has_no_counts(content: Option<&FileContent>) -> bool {
    match content {
        Some(FileContent::NoText(reason)) => {
            matches!(reason, NoText::Submodule | NoText::Filtered)
        }
        Some(FileContent::Text(text)) => text.rows.is_empty() && text.no_lines.is_none(),
        Some(FileContent::Failed(_)) | None => false,
    }
}

pub struct BodyOf {
    pub key: SharedString,
    pub ask_error: Option<SharedString>,
    pub view: WeakEntity<StoryView>,
}

impl BodyOf {
    pub fn render(self, body: Body, cx: &App) -> AnyElement {
        match body {
            Body::Loading => line(labels::LOADING_DIFF, cx).into_any_element(),
            Body::NoLines(why) => line(why, cx).into_any_element(),
            Body::TooBig => line(labels::TOO_BIG, cx)
                .child(self.open_in_the_editor(cx))
                .child(".")
                .into_any_element(),
            Body::Failed(message) => {
                let buttons = vec![self.try_again(cx), self.ask(cx)];
                let band = ErrorBand {
                    title: labels::DIFF_FAILED,
                    text: message,
                    text_role: TextRole::MonoSmall,
                    output: None,
                    indent: PATH_INDENT,
                    ask_error: self.ask_error,
                };
                error_band(band, buttons, cx).into_any_element()
            }
            Body::Gone { is_plain } => {
                let buttons = vec![self.ask(cx)];
                let band = ErrorBand {
                    title: labels::gone(is_plain),
                    text: labels::WORKTREE_GONE_MEANS.into(),
                    text_role: TextRole::Detail,
                    output: None,
                    indent: PATH_INDENT,
                    ask_error: self.ask_error,
                };
                error_band(band, buttons, cx).into_any_element()
            }
        }
    }

    fn open_in_the_editor(&self, cx: &App) -> Stateful<Div> {
        let (view, key) = (self.view.clone(), self.key.clone());
        let selector = format!("open-in-the-editor-{key}");
        text_button(
            div().id(SharedString::from(selector.clone())),
            labels::OPEN_IT_IN_THE_EDITOR,
            cx,
        )
        .debug_selector(move || selector)
        .pl_1()
        .text_color(hsla(cx.palette().tako_blue_text))
        .hover(|link| link.underline())
        .on_click(move |_, _, cx| {
            view.update(cx, |view, cx| view.open_in_the_editor(&key, cx))
                .ok();
        })
        .child(labels::OPEN_IT_IN_THE_EDITOR)
    }

    fn try_again(&self, cx: &App) -> Stateful<Div> {
        let (view, key) = (self.view.clone(), self.key.clone());
        let selector = format!("try-again-{key}");
        button(
            SharedString::from(selector.clone()),
            labels::TRY_AGAIN,
            ButtonKind::Secondary,
            cx,
        )
        .debug_selector(move || selector)
        .on_click(move |_, _, cx| {
            view.update(cx, |view, cx| view.try_again(&key, cx)).ok();
        })
    }

    fn ask(&self, cx: &App) -> Stateful<Div> {
        let (view, key) = (self.view.clone(), self.key.clone());
        let id = SharedString::from(format!("ask-about-{key}"));
        let ask = Rc::new(move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            view.update(cx, |view, cx| view.ask_an_agent(&key, cx)).ok();
        });
        ask_button(id, ask, cx)
    }
}

fn line(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .flex()
        .items_center()
        .min_h(px(HEIGHT))
        .py_2()
        .pl(px(PATH_INDENT))
        .pr_4()
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(cx.palette().muted))
        .child(text.into())
}
