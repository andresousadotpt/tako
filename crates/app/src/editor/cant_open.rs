use gpui::{
    AnyElement, App, Div, InteractiveElement, IntoElement, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled, div, px,
};

use crate::editor::another_app;
use crate::editor::file_store::{CantOpen, WhyNot};
use crate::editor::labels;
use crate::editor::system_settings::open_system_settings;
use crate::parts::button::{ButtonKind, button};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub fn cant_open(
    file: &CantOpen,
    ask_an_agent: Stateful<Div>,
    ask_error: Option<SharedString>,
    cx: &App,
) -> Div {
    let palette = cx.palette();
    let ask_error = ask_error.map(|error| {
        div()
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(palette.error))
            .child(error)
    });
    div()
        .debug_selector(|| "cant-open".to_string())
        .flex()
        .flex_col()
        .flex_1()
        .gap(px(9.))
        .px_6()
        .pt(px(46.))
        .bg(hsla(palette.background))
        .child(
            div()
                .text_role(TextRole::Label, cx)
                .text_size(px(16.))
                .line_height(px(19.))
                .text_color(hsla(palette.text))
                .child(labels::what_tako_cant_do(&file.reason)),
        )
        .child(
            div()
                .text_role(TextRole::Body, cx)
                .text_color(hsla(palette.muted))
                .child(labels::why_not(&file.reason)),
        )
        .child(
            div()
                .flex()
                .gap_2()
                .pt(px(10.))
                .children(buttons(file, ask_an_agent, cx)),
        )
        .children(ask_error)
}

fn buttons(file: &CantOpen, ask_an_agent: Stateful<Div>, cx: &App) -> Vec<AnyElement> {
    let buttons = match file.reason {
        WhyNot::Binary | WhyNot::OtherEncoding | WhyNot::TooBig => {
            vec![open_in_another_app(file, cx)]
        }
        WhyNot::Folder | WhyNot::NotAFile => vec![show_in_finder(file, cx)],
        WhyNot::BlockedByMacOs => vec![open_system_settings(cx), ask_an_agent],
        WhyNot::NotThere | WhyNot::PermissionDenied | WhyNot::Failed(_) => vec![ask_an_agent],
    };
    buttons
        .into_iter()
        .map(IntoElement::into_any_element)
        .collect()
}

fn open_in_another_app(file: &CantOpen, cx: &App) -> Stateful<Div> {
    let path = file.path.clone();
    let label = labels::OPEN_IN_ANOTHER_APP;
    button("open-in-another-app", label, ButtonKind::Secondary, cx)
        .debug_selector(|| "open-in-another-app".to_string())
        .on_click(move |_, _, cx| another_app::open(&path, cx))
}

fn show_in_finder(file: &CantOpen, cx: &App) -> Stateful<Div> {
    let path = file.path.clone();
    let label = labels::SHOW_IN_FINDER;
    button("show-in-finder", label, ButtonKind::Secondary, cx)
        .debug_selector(|| "show-in-finder".to_string())
        .on_click(move |_, _, cx| cx.reveal_path(&path))
}
