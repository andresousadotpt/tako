use gpui::prelude::FluentBuilder;
use gpui::{
    App, Context, Div, InteractiveElement, ParentElement, Stateful, StatefulInteractiveElement,
    Styled, div, px,
};
use tako_protocol::learner::{LearnerMapResult, MapArea};
use tako_terminal::visible;

use super::super::BrainMap;
use super::super::area::is_a_folder;
use super::super::view::Room;
use super::treemap::{Place, pack};
use crate::labels::brain_map as labels;
use crate::parts::button::{NamedButton, is_a_stop_for_tab};
use crate::theme::palette::{Color, Palette};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const HEIGHT: f32 = 250.;
const HEIGHT_WHEN_NARROW: f32 = 204.;
const ALL_THE_SAME: (f32, f32) = (120., 60.);
const WHILE_COUNTING: usize = 5;
const HIGH_ENOUGH_FOR_TWO_LINES: f32 = 54.;
const WIDE_ENOUGH_FOR_TWO_LINES: f32 = 120.;
const WIDE_ENOUGH_FOR_A_COUNT: f32 = 170.;
const GAP: f32 = 4.;
const LEGEND: f32 = 12.;

pub(in super::super) struct Shade {
    fill: Color,
    text: Color,
}

pub(in super::super) fn shade(level: u8, palette: &Palette) -> Option<Shade> {
    let place = match level {
        0 => return None,
        1 | 2 => 0,
        3 => 1,
        4 => 2,
        _ => 3,
    };
    Some(Shade {
        fill: palette.known[place],
        text: palette.on_known[place],
    })
}

pub(in super::super) fn colored(element: Div, level: u8, cx: &App) -> Div {
    let palette = cx.palette();
    match shade(level, palette) {
        Some(shade) => element.bg(hsla(shade.fill)).text_color(hsla(shade.text)),
        None => in_fog(element, cx),
    }
}

fn in_fog(element: Div, cx: &App) -> Div {
    let palette = cx.palette();
    element
        .border_1()
        .border_dashed()
        .border_color(hsla(palette.faint))
        .bg(hsla(palette.subtle))
        .text_color(hsla(palette.muted))
}

fn name_of_the_box(area: &MapArea, folder: &str) -> String {
    visible(area.path.strip_prefix(folder).unwrap_or(&area.path))
}

fn at(place: &Place) -> Div {
    div()
        .absolute()
        .left(px(place.left))
        .top(px(place.top))
        .w(px(place.width))
        .h(px(place.height))
}

pub(super) fn empty(cx: &App) -> Div {
    let (width, height) = ALL_THE_SAME;
    let boxes =
        (0..WHILE_COUNTING).map(|_| in_fog(div(), cx).w(px(width)).h(px(height)).rounded(px(6.)));
    div()
        .debug_selector(|| "counting-boxes".to_string())
        .flex()
        .flex_wrap()
        .gap(px(GAP))
        .children(boxes)
}

pub(super) fn legend(cx: &App) -> Div {
    let palette = cx.palette();
    let means = |level: u8, name: &'static str| {
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .child(colored(div(), level, cx).size(px(LEGEND)).rounded(px(3.)))
            .child(name)
    };
    div()
        .flex()
        .flex_none()
        .flex_wrap()
        .items_center()
        .gap(px(14.))
        .mt(px(15.))
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(palette.muted))
        .child(means(4, labels::YOU_KNOW_IT))
        .child(means(2, labels::GETTING_THERE))
        .child(means(0, labels::NEVER_READ))
        .child(labels::SIZE_IS_LINES)
}

impl BrainMap {
    pub(super) fn boxes(&self, map: &LearnerMapResult, room: Room, cx: &Context<BrainMap>) -> Div {
        let height = if room.is_wide {
            HEIGHT
        } else {
            HEIGHT_WHEN_NARROW
        };
        let lines: Vec<u32> = map.boxes.iter().map(|area| area.lines).collect();
        let packed = pack(&lines, map.smaller_lines, room.map, height);
        let shown = map.boxes.len() - packed.folded;
        let boxes = map.boxes[..shown].iter().zip(&packed.places);
        let boxes = boxes.enumerate().map(|(index, (area, place))| {
            let says = self.under_the_name(area, place);
            self.area(index, area, at(place), says, cx)
        });
        let folded = u32::try_from(packed.folded).unwrap_or(u32::MAX);
        let more = packed.places.get(shown).map(|place| {
            let more = labels::more_boxes(folded.saturating_add(map.smaller_boxes));
            in_fog(at(place), cx)
                .debug_selector(|| "more-boxes".to_string())
                .rounded(px(6.))
                .pl(px(12.))
                .pt(px(10.))
                .text_role(TextRole::Mono, cx)
                .truncate()
                .child(more)
        });
        div()
            .debug_selector(|| "boxes".to_string())
            .relative()
            .flex_none()
            .w_full()
            .h(px(height))
            .children(boxes)
            .children(more)
    }

    pub(super) fn same_size(&self, map: &LearnerMapResult, cx: &Context<BrainMap>) -> Div {
        let (width, height) = ALL_THE_SAME;
        let boxes = map.boxes.iter().enumerate().map(|(index, area)| {
            let place = div().w(px(width)).h(px(height));
            self.area(index, area, place, None, cx)
        });
        div()
            .debug_selector(|| "boxes".to_string())
            .flex()
            .flex_wrap()
            .gap(px(GAP))
            .mt(px(12.))
            .children(boxes)
    }

    fn under_the_name(&self, area: &MapArea, place: &Place) -> Option<String> {
        if place.height < HIGH_ENOUGH_FOR_TWO_LINES || place.width < WIDE_ENOUGH_FOR_TWO_LINES {
            return None;
        }
        let is_folder = is_a_folder(&area.path);
        Some(match area.level {
            0 if self.map.is_all_new() => labels::files(area.files),
            0 if is_folder && place.width >= WIDE_ENOUGH_FOR_A_COUNT => {
                labels::never_read_files(area.files)
            }
            _ => labels::level(area).to_string(),
        })
    }

    fn area(
        &self,
        index: usize,
        area: &MapArea,
        place: Div,
        says: Option<String>,
        cx: &Context<BrainMap>,
    ) -> Stateful<Div> {
        let palette = cx.palette();
        let name = name_of_the_box(area, &self.map.folder);
        let is_picked = self.is_picked_here(&area.path);
        let picked = area.clone();
        let selector = format!("area-{}", area.path);
        let active = hsla(palette.active);
        let shown = colored(place, area.level, cx)
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(6.))
            .px(px(12.))
            .pt(px(10.))
            .when(is_picked, |shown| {
                shown
                    .border_2()
                    .border_dashed()
                    .border_color(hsla(palette.tako_blue_text))
                    .px(px(11.))
                    .pt(px(9.))
            })
            .child(
                div()
                    .text_role(TextRole::Mono, cx)
                    .truncate()
                    .child(name.clone()),
            )
            .children(says.clone().map(|says| {
                div()
                    .mt(px(3.))
                    .text_role(TextRole::Detail, cx)
                    .truncate()
                    .child(says)
            }));
        let level = labels::level(area);
        is_a_stop_for_tab(
            shown
                .id(("area", index))
                .button_named(format!("{name}, {level}")),
        )
        .debug_selector(move || selector)
        .aria_selected(is_picked)
        .cursor_pointer()
        .focus_visible(move |style| style.border_2().border_color(active))
        .on_click(cx.listener(move |page, _, window, cx| {
            page.pick_a_box(picked.clone(), window, cx);
        }))
    }
}
