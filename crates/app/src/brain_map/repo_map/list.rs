use gpui::prelude::FluentBuilder;
use gpui::{
    App, Context, Div, InteractiveElement, ParentElement, Stateful, StatefulInteractiveElement,
    Styled, Window, div, px, relative,
};
use gpui_component::Icon;
use gpui_component::input::Input;
use gpui_kit_assets::IconName;
use tako_protocol::learner::{LearnerMapResult, MapArea, MapSort};
use tako_terminal::visible;

use super::super::BrainMap;
use super::super::menus::MenuOf;
use super::super::view::Room;
use crate::labels::brain_map as labels;
use crate::parts::button::{NamedButton, is_a_stop_for_tab};
use crate::parts::repo_badge::name_of_repo;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const HEAD: f32 = 34.;
const ROW: f32 = 36.;
const SIDE: f32 = 14.;
const LEVEL_STARTS_AT: f32 = 0.45;
const CHANGE_STARTS_AT: f32 = 0.62;
const HIGHEST_LEVEL: u8 = 5;
const DOT: f32 = 8.;
const BETWEEN_DOTS: f32 = 5.;

pub(in super::super) fn dots(level: u8, cx: &App) -> Div {
    let blue = hsla(cx.palette().tako_blue_text);
    let dots = (0..HIGHEST_LEVEL).map(|dot| {
        div()
            .size(px(DOT))
            .rounded_full()
            .border_1()
            .border_color(blue)
            .when(dot < level, |own| own.bg(blue))
    });
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(BETWEEN_DOTS))
        .children(dots)
}

fn columns(path: Div, level: Div, change: Div) -> Div {
    let level_width = CHANGE_STARTS_AT - LEVEL_STARTS_AT;
    div()
        .flex()
        .items_center()
        .child(path.w(relative(LEVEL_STARTS_AT)).pl(px(SIDE)).pr(px(8.)))
        .child(level.w(relative(level_width)).flex_none())
        .child(change.flex_1().min_w_0().pr(px(SIDE)))
}

impl BrainMap {
    pub(super) fn list(&self, map: &LearnerMapResult, room: Room, cx: &Context<BrainMap>) -> Div {
        div()
            .flex()
            .flex_col()
            .flex_none()
            .mt(px(16.))
            .gap(px(12.))
            .child(self.filter_and_sort(room, cx))
            .child(self.table(map, cx))
    }

    fn filter_and_sort(&self, room: Room, cx: &Context<BrainMap>) -> Div {
        let palette = cx.palette();
        let icon = Icon::new(IconName::Search)
            .size(px(12.))
            .text_color(hsla(palette.muted));
        let input = Input::new(&self.map.filter)
            .prefix(icon)
            .cleanable(true)
            .text_role(TextRole::Body, cx);
        let sort = if room.is_wide {
            labels::sorted_by(self.map.sort)
        } else {
            labels::SORT.to_string()
        };
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .debug_selector(|| "filter-the-list".to_string())
                    .flex_1()
                    .min_w_0()
                    .child(Styled::h(input, px(30.))),
            )
            .child(self.dropdown_that_opens(
                MenuOf::Sorts,
                labels::sorted_by(self.map.sort),
                sort,
                cx,
            ))
    }

    fn table(&self, map: &LearnerMapResult, cx: &Context<BrainMap>) -> Div {
        let palette = cx.palette();
        let typed = self.map.filter.read(cx).value().trim().to_string();
        let nothing = map.rows.is_empty().then(|| {
            div()
                .debug_selector(|| "nothing-in-the-list".to_string())
                .px(px(SIDE))
                .py(px(10.))
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.muted))
                .child(labels::nothing_has(&visible(&typed)))
        });
        let rows = map.rows.iter().enumerate();
        let rows = rows.map(|(index, area)| self.row(index, area, cx));
        div()
            .debug_selector(|| "files-and-folders".to_string())
            .flex()
            .flex_col()
            .flex_none()
            .rounded(px(8.))
            .border_1()
            .border_color(hsla(palette.border))
            .overflow_hidden()
            .child(self.table_head(cx))
            .children(rows)
            .children(nothing)
    }

    fn table_head(&self, cx: &Context<BrainMap>) -> Div {
        let sort = self.map.sort;
        let arrow = |up: MapSort, down: Option<MapSort>| {
            if sort == up {
                Some("↑")
            } else if Some(sort) == down {
                Some("↓")
            } else {
                None
            }
        };
        let level = arrow(MapSort::KnownLeast, Some(MapSort::KnownBest));
        let change = (sort == MapSort::NewestChange).then_some("↓");
        columns(
            div().child(labels::with_an_arrow(
                labels::PATH,
                arrow(MapSort::Path, None),
            )),
            div().child(labels::with_an_arrow(labels::YOU_KNOW_IT, level)),
            div().child(labels::with_an_arrow(labels::LAST_CHANGE, change)),
        )
        .h(px(HEAD))
        .text_role(TextRole::Section, cx)
        .text_color(hsla(cx.palette().muted))
    }

    fn row(&self, index: usize, area: &MapArea, cx: &Context<BrainMap>) -> Stateful<Div> {
        let palette = cx.palette();
        let is_picked = self.is_picked_here(&area.path);
        let hover = hsla(palette.fill);
        let active = hsla(palette.active);
        let change = area.last_change.as_ref().map(labels::last_change);
        let path = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .min_w_0()
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_role(TextRole::Mono, cx)
                    .text_color(hsla(palette.text))
                    .child(visible(&area.path)),
            )
            .children(area.is_high_stakes.then(|| high_stakes(cx)));
        let change = div()
            .truncate()
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(palette.muted))
            .children(change);
        let picked = area.clone();
        let selector = format!("row-{}", area.path);
        let name = format!("{}, {}", visible(&area.path), labels::level(area));
        let row = columns(path, div().child(dots(area.level, cx)), change)
            .id(("row", index))
            .button_named(name);
        is_a_stop_for_tab(row)
            .debug_selector(move || selector)
            .aria_selected(is_picked)
            .h(px(ROW))
            .border_t_1()
            .border_color(hsla(palette.border))
            .cursor_pointer()
            .map(|row| match is_picked {
                true => row.bg(hsla(palette.ice)),
                false => row.hover(move |style| style.bg(hover)),
            })
            .focus_visible(move |style| style.border_color(active))
            .on_click(cx.listener(move |page, _, window, cx| {
                page.pick_a_box(picked.clone(), window, cx);
            }))
    }

    pub(in super::super) fn say_what_the_filter_searches(
        &mut self,
        window: &mut Window,
        cx: &mut Context<BrainMap>,
    ) {
        let Some(count) = self.map.drawn().map(|map| map.files_and_folders) else {
            return;
        };
        let place = if self.map.folder.is_empty() {
            let repo = self.repo_on_the_map();
            repo.map(|repo| name_of_repo(repo, cx)).unwrap_or_default()
        } else {
            visible(&self.map.folder)
        };
        let says = labels::filter(count, &place);
        if self.map.filter_says != says {
            self.map.filter_says.clone_from(&says);
            self.map
                .filter
                .update(cx, |filter, cx| filter.set_placeholder(says, window, cx));
        }
    }
}

fn high_stakes(cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex_none()
        .px(px(7.))
        .py(px(2.))
        .rounded(px(4.))
        .border_1()
        .border_color(hsla(palette.border))
        .text_role(TextRole::Small, cx)
        .text_color(hsla(palette.muted))
        .child(labels::HIGH_STAKES)
}
