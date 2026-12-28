use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Context, Div, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Render, StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::Icon;
use gpui_kit_assets::IconName;

use super::ResetLearnerModel;
use super::brain_map::{self, MAP_WIDTH, Map};
use crate::focus::stays_inside;
use crate::parts::button::{ButtonKind, button};
use crate::parts::dialog::{dialog_box, over_the_window, title_line};
use crate::settings_page::labels::reset as labels;
use crate::settings_page::pictures::arrow::arrow;
use crate::theme::palette::Color;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const WIDTH: f32 = 700.;
const BESIDE_THE_EDGE: f32 = -20.;
const ARROW: f32 = 36.;
const SIDE_WIDTH: f32 = 308.;
const MARK: f32 = 12.;

impl Render for ResetLearnerModel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dialog = self.asking.as_ref().map(|asking| {
            over_the_window(
                "reset-learner-model-scrim",
                self.question(&asking.focus, cx),
                cx,
            )
        });
        div().absolute().inset_0().children(dialog)
    }
}

impl ResetLearnerModel {
    fn question(&self, focus: &FocusHandle, cx: &Context<ResetLearnerModel>) -> AnyElement {
        let palette = cx.palette();
        let heading = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(title_line(cx).child(labels::QUESTION))
            .child(labels::NO_UNDO);
        let maps = div()
            .flex()
            .items_center()
            .pl(px(37.))
            .pt(px(6.))
            .child(with_a_caption(Map::Known, labels::NOW, cx))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .justify_center()
                    .w(px(88.))
                    .mb(px(20.))
                    .child(arrow(ARROW, cx)),
            )
            .child(with_a_caption(Map::Fog, labels::AFTER, cx));
        let lists = div()
            .flex()
            .gap(px(26.))
            .pl(px(37.))
            .child(list(
                labels::GOES_AWAY,
                labels::WHAT_GOES_AWAY,
                (IconName::X, palette.error),
                cx,
            ))
            .child(list(
                labels::STAYS,
                labels::WHAT_STAYS,
                (IconName::Check, palette.success),
                cx,
            ));
        dialog_box("reset-question", WIDTH, cx)
            .track_focus(focus)
            .map(|panel| stays_inside(panel, focus))
            .on_key_down(cx.listener(|reset, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    reset.close(window, cx);
                }
            }))
            .child(heading)
            .child(maps)
            .child(lists)
            .child(self.answers(cx))
            .into_any_element()
    }

    fn answers(&self, cx: &Context<ResetLearnerModel>) -> Div {
        let cancel = button("cancel-reset", labels::CANCEL, ButtonKind::Secondary, cx)
            .debug_selector(|| "cancel-reset".to_string())
            .on_click(cx.listener(|reset, _, window, cx| reset.close(window, cx)));
        let yes = button("reset-now", labels::YES_RESET, ButtonKind::Danger, cx)
            .debug_selector(|| "reset-now".to_string())
            .on_click(cx.listener(|reset, _, window, cx| {
                reset.close(window, cx);
                reset.reset(cx);
            }));
        div()
            .flex()
            .justify_end()
            .gap_2()
            .mx(px(BESIDE_THE_EDGE))
            .mt(px(4.))
            .px_5()
            .pt(px(12.))
            .mb(px(-4.))
            .border_t_1()
            .border_color(hsla(cx.palette().border))
            .child(cancel)
            .child(yes)
    }
}

fn with_a_caption(map: Map, caption: &'static str, cx: &App) -> Div {
    div()
        .flex()
        .flex_none()
        .flex_col()
        .items_center()
        .gap(px(6.))
        .w(px(MAP_WIDTH))
        .child(brain_map::draw(map, cx))
        .child(
            div()
                .text_role(TextRole::Small, cx)
                .text_color(hsla(cx.palette().muted))
                .child(caption),
        )
}

fn list(
    heading: &'static str,
    lines: [&'static str; 3],
    (icon, color): (IconName, Color),
    cx: &App,
) -> Div {
    let palette = cx.palette();
    let lines = lines.map(|line| {
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                Icon::new(icon)
                    .size(px(MARK))
                    .flex_none()
                    .text_color(hsla(color)),
            )
            .child(
                div()
                    .text_role(TextRole::Body, cx)
                    .text_color(hsla(palette.text))
                    .child(line),
            )
    });
    div()
        .flex()
        .flex_none()
        .flex_col()
        .gap(px(6.))
        .w(px(SIDE_WIDTH))
        .child(
            div()
                .text_role(TextRole::Button, cx)
                .text_color(hsla(palette.muted))
                .child(heading),
        )
        .children(lines)
}
