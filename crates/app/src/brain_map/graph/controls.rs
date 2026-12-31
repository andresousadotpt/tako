use gpui::{
    App, Context, Div, InteractiveElement, ParentElement, Stateful, StatefulInteractiveElement,
    Styled, div, px,
};
use gpui_component::Icon;
use gpui_component::input::Input;
use gpui_kit_assets::IconName;

use super::super::menus::MenuOf;
use super::super::repo_map::boxes::colored;
use super::super::view::Room;
use super::super::{BrainMap, View};
use super::Graph;
use super::view::over_the_graph;
use crate::labels::brain_map as labels;
use crate::parts::button::text_button;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const SEARCH: f32 = 198.;
const SEARCH_WHEN_NARROW: f32 = 158.;
const KEY: f32 = 12.;
const TOOLBAR: f32 = 30.;

impl Graph {
    pub fn headline(&self, room: Room, has_a_repo: bool) -> String {
        match self.drawn() {
            None => String::new(),
            Some(graph) if has_a_repo && graph.concepts > 0 => {
                format!("You know {}% of it.", graph.known_percent)
            }
            Some(graph) if room.is_wide || graph.concepts == 0 => {
                labels::how_much_is_in_it(graph, self.worked_on)
            }
            Some(graph) => labels::repos(graph.repos),
        }
    }
}

impl BrainMap {
    pub(in super::super) fn graph_filters(
        &self,
        room: Room,
        cx: &Context<BrainMap>,
    ) -> Option<Div> {
        if self.view != View::Graph {
            return None;
        }
        let (width, show) = if room.is_wide {
            (SEARCH, None)
        } else {
            (SEARCH_WHEN_NARROW, Some(self.show_dropdown(room, cx)))
        };
        let icon = Icon::new(IconName::Search)
            .size(px(12.))
            .text_color(hsla(cx.palette().muted));
        let search = Input::new(&self.graph.search)
            .prefix(icon)
            .cleanable(true)
            .text_role(TextRole::Detail, cx);
        let when = labels::worked_on_when(self.graph.worked_on);
        let shown = if room.is_wide {
            when.clone()
        } else {
            labels::WORKED_ON.to_string()
        };
        Some(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.))
                .child(self.dropdown_that_opens(MenuOf::WorkedOn, when, shown, cx))
                .children(show)
                .child(
                    div()
                        .debug_selector(|| "search-the-graph".to_string())
                        .w(px(width))
                        .child(Styled::h(search, px(28.))),
                ),
        )
    }

    fn show_dropdown(&self, room: Room, cx: &Context<BrainMap>) -> Div {
        let shows = labels::shows(self.graph.show);
        let shown = if room.is_wide {
            shows.clone()
        } else {
            labels::SHOW.to_string()
        };
        self.dropdown_that_opens(MenuOf::Show, shows, shown, cx)
    }

    pub(in super::super) fn graph_legend(&self, room: Room, cx: &Context<BrainMap>) -> Option<Div> {
        if self.view != View::Graph || !room.is_wide {
            return None;
        }
        let palette = cx.palette();
        let level = |level: u8| colored(div(), level, cx).size(px(KEY)).rounded(px(3.));
        let bridge = div()
            .w(px(18.))
            .border_t_2()
            .border_dashed()
            .border_color(hsla(palette.tako_blue_text));
        let keys = [
            (level(4).rounded_full(), labels::CONCEPT),
            (level(4), labels::CODE_IN_A_REPO),
            (level(4), labels::YOU_KNOW_IT),
            (level(2), labels::GETTING_THERE),
            (level(0), labels::NEVER_READ),
            (bridge, labels::BRIDGE),
        ];
        let keys = keys.map(|(key, name)| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.))
                .child(key.flex_none())
                .child(name)
        });
        Some(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .debug_selector(|| "graph-legend".to_string())
                        .flex()
                        .items_center()
                        .gap(px(14.))
                        .text_role(TextRole::Detail, cx)
                        .text_color(hsla(palette.muted))
                        .children(keys),
                )
                .child(self.show_dropdown(room, cx)),
        )
    }

    pub(super) fn toolbar(&self, cx: &Context<BrainMap>) -> Div {
        let palette = cx.palette();
        let imports = if self.graph.has_imports {
            labels::IMPORTS_ON
        } else {
            labels::IMPORTS_OFF
        };
        let replay = format!("▸ {}", labels::REPLAY_THIS_WEEK);
        let bar = over_the_graph(div(), cx)
            .debug_selector(|| "graph-tools".to_string())
            .flex()
            .items_center()
            .gap(px(14.))
            .h(px(TOOLBAR))
            .px(px(13.))
            .rounded(px(8.))
            .border_1()
            .border_color(hsla(palette.border))
            .bg(hsla(palette.background))
            .text_role(TextRole::Detail, cx)
            .child(
                tool("zoom-out", labels::ZOOM_OUT, "−".to_string(), cx)
                    .on_click(cx.listener(|page, _, _, cx| page.zoom(false, cx))),
            )
            .child(
                tool("zoom-in", labels::ZOOM_IN, "+".to_string(), cx)
                    .on_click(cx.listener(|page, _, _, cx| page.zoom(true, cx))),
            )
            .child(
                tool(
                    "show-all-of-it",
                    labels::SHOW_ALL_OF_IT,
                    "⤢".to_string(),
                    cx,
                )
                .on_click(cx.listener(|page, _, _, cx| page.show_all_of_it(cx))),
            )
            .child(
                tool("replay-this-week", labels::REPLAY_THIS_WEEK, replay, cx)
                    .on_click(cx.listener(|page, _, _, cx| page.start_or_stop_the_replay(cx))),
            )
            .child(
                tool("imports", imports, imports.to_string(), cx)
                    .text_color(hsla(palette.muted))
                    .on_click(cx.listener(|page, _, _, cx| page.show_or_hide_imports(cx))),
            );
        div()
            .absolute()
            .bottom(px(16.))
            .left_0()
            .w_full()
            .flex()
            .justify_center()
            .child(bar)
    }
}

fn tool(id: &'static str, name: &'static str, shown: String, cx: &App) -> Stateful<Div> {
    text_button(div().id(id), name, cx)
        .debug_selector(move || id.to_string())
        .text_color(hsla(cx.palette().text))
        .child(shown)
}
