use gpui::{
    Context, Div, InteractiveElement, ParentElement, Stateful, StatefulInteractiveElement, Styled,
    div, px,
};

use super::view::Room;
use super::{BrainMap, View};
use crate::labels::brain_map as labels;
use crate::parts::button::{NamedButton, is_a_stop_for_tab};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const SWITCH_HEIGHT: f32 = 30.;
const AROUND_A_VIEW: f32 = 3.;

impl BrainMap {
    pub(super) fn head(&self, room: Room, cx: &Context<BrainMap>) -> Div {
        let palette = cx.palette();
        let title = div()
            .text_role(TextRole::Title, cx)
            .text_color(hsla(palette.text))
            .child(labels::TITLE);
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(5.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(title)
                    .child(self.switch(cx)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(self.repo_dropdown(cx))
                    .child(
                        div()
                            .debug_selector(|| "headline".to_string())
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_role(TextRole::Body, cx)
                            .text_color(hsla(palette.muted))
                            .child(self.headline(room)),
                    )
                    .children(self.graph_filters(room, cx)),
            )
            .children(self.graph_legend(room, cx))
    }

    fn headline(&self, room: Room) -> String {
        match self.view {
            View::Graph => self.graph.headline(room, self.repo.is_some()),
            View::RepoMap => self.map.headline(room),
        }
    }

    fn switch(&self, cx: &Context<BrainMap>) -> Div {
        div()
            .flex()
            .flex_none()
            .h(px(SWITCH_HEIGHT))
            .p(px(AROUND_A_VIEW))
            .gap(px(1.))
            .rounded(px(8.))
            .bg(hsla(cx.palette().border))
            .child(self.tab("view-graph", labels::GRAPH, View::Graph, cx))
            .child(self.tab("view-repo-map", labels::REPO_MAP, View::RepoMap, cx))
    }

    fn tab(
        &self,
        id: &'static str,
        name: &'static str,
        view: View,
        cx: &Context<BrainMap>,
    ) -> Stateful<Div> {
        let palette = cx.palette();
        let is_on = self.view == view;
        let active = hsla(palette.active);
        let tab = is_a_stop_for_tab(div().id(id).button_named(name))
            .debug_selector(move || id.to_string())
            .aria_selected(is_on)
            .flex()
            .items_center()
            .h_full()
            .px(px(13.))
            .rounded(px(6.))
            .border_1()
            .border_color(gpui::transparent_black())
            .cursor_pointer()
            .focus_visible(move |style| style.border_color(active))
            .on_click(cx.listener(move |page, _, _, cx| page.show_the(view, cx)))
            .child(name);
        if is_on {
            tab.bg(hsla(palette.background))
                .text_role(TextRole::Button, cx)
                .text_color(hsla(palette.text))
        } else {
            tab.text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.text_soft))
        }
    }
}
