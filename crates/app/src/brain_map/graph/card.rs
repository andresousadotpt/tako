use gpui::{
    App, Context, Div, InteractiveElement, ParentElement, Stateful, StatefulInteractiveElement,
    Styled, div, px,
};
use tako_protocol::learner::{GraphNode, WhereItShowsUp};
use tako_terminal::visible;

use super::super::BrainMap;
use super::super::repo_map::boxes::colored;
use super::super::repo_map::list::dots;
use super::super::view::{card_box, sentence};
use super::layout::NodeId;
use super::view::over_the_graph;
use super::{Bridge, PickedConcept};
use crate::labels::brain_map as labels;
use crate::parts::button::{ButtonKind, button, text_button};
use crate::parts::repo_badge::{BadgeSize, name_of_repo, repo_badge};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const KEY: f32 = 12.;
const IN_FROM_THE_EDGE: f32 = 12.;

impl BrainMap {
    pub(super) fn concept_card(&self, cx: &Context<BrainMap>) -> Option<Div> {
        let picked = self.graph.picked.as_ref()?;
        let palette = cx.palette();
        let known = picked.known.as_ref();
        let about = known.and_then(|known| known.about.as_deref()).map(visible);
        let proven = known.and_then(|known| known.last_proven.as_deref());
        let proven = proven.and_then(labels::last_proven);
        let says: Vec<String> = about.into_iter().chain(proven).collect();
        let says = (!says.is_empty()).then(|| sentence(says.join(" "), cx).mt(px(12.)));
        let bridge = self.graph.bridge_of_the_picked();
        let bridge = bridge.map(|bridge| self.bridge_box(bridge, cx));
        let kind = div()
            .text_role(TextRole::Small, cx)
            .text_color(hsla(palette.muted))
            .child(labels::CONCEPT);
        Some(
            card_box("concept-card", cx)
                .child(self.title_of_the_concept(picked, TextRole::SectionTitle, kind, cx))
                .children(says)
                .children(places(picked, cx))
                .children(bridge)
                .children(self.practice_and_quiz(picked, cx)),
        )
    }

    fn title_of_the_concept(
        &self,
        picked: &PickedConcept,
        role: TextRole,
        right: Div,
        cx: &App,
    ) -> Div {
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                colored(div(), self.level_of_the_picked(picked), cx)
                    .flex_none()
                    .size(px(KEY))
                    .rounded_full(),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_role(role, cx)
                    .text_color(hsla(cx.palette().text))
                    .child(visible(&picked.name)),
            )
            .child(right.flex_none())
    }

    fn level_of_the_picked(&self, picked: &PickedConcept) -> u8 {
        let known = picked.known.as_ref().map(|known| known.level);
        let drawn = || {
            let mut nodes = self.graph.drawn()?.nodes.iter();
            nodes.find_map(|node| match node {
                GraphNode::Concept { name, level } if *name == picked.name => Some(*level),
                _ => None,
            })
        };
        let level = known.or_else(drawn).unwrap_or_default();
        let node = NodeId::Concept(picked.name.clone());
        self.graph.level_of(&node, level)
    }

    fn bridge_box(&self, bridge: Bridge, cx: &Context<BrainMap>) -> Div {
        let palette = cx.palette();
        let why = labels::why_the_bridge(
            &visible(&bridge.concept),
            &name_of_repo(&bridge.known_in, cx),
            &name_of_repo(&bridge.repo, cx),
            &visible(&bridge.path),
        );
        div()
            .debug_selector(|| "bridge-box".to_string())
            .flex()
            .flex_col()
            .mt(px(14.))
            .p(px(11.))
            .rounded(px(8.))
            .border_1()
            .border_color(hsla(palette.ice_strong))
            .bg(hsla(palette.ice))
            .child(
                div()
                    .text_role(TextRole::Label, cx)
                    .text_color(hsla(palette.tako_blue_text))
                    .child(labels::BRIDGE_WITH_ITS_MARK),
            )
            .child(sentence(why, cx).mt(px(5.)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .mt(px(8.))
                    .child(self.show_me(bridge.clone(), cx))
                    .child(self.later(bridge, cx)),
            )
    }

    fn show_me(&self, bridge: Bridge, cx: &Context<BrainMap>) -> Stateful<Div> {
        button("show-me", labels::SHOW_ME, ButtonKind::Primary, cx)
            .debug_selector(|| "show-me".to_string())
            .on_click(cx.listener(move |page, _, _, cx| {
                let known_in = name_of_repo(&bridge.known_in, cx);
                let (concept, path) = (visible(&bridge.concept), visible(&bridge.path));
                let prompt = labels::ask_to_be_shown(&concept, &known_in, &path);
                page.start_with(&bridge.repo, prompt, cx);
            }))
    }

    fn later(&self, bridge: Bridge, cx: &Context<BrainMap>) -> Stateful<Div> {
        button("later", labels::LATER, ButtonKind::Secondary, cx)
            .debug_selector(|| "later".to_string())
            .on_click(cx.listener(move |page, _, _, cx| page.put_off(bridge.clone(), cx)))
    }

    fn practice_and_quiz(&self, picked: &PickedConcept, cx: &Context<BrainMap>) -> Option<Div> {
        let known = picked.known.as_ref()?;
        let palette = cx.palette();
        let quiz = text_button(div().id("quiz-me"), labels::QUIZ_ME_SHORT, cx)
            .debug_selector(|| "quiz-me".to_string())
            .text_color(hsla(palette.tako_blue_text))
            .on_click(cx.listener(|page, _, _, cx| page.quiz_on_the_concept(cx)))
            .child(labels::QUIZ_ME_LINK);
        Some(
            div()
                .flex()
                .items_center()
                .justify_between()
                .mt(px(16.))
                .text_role(TextRole::Body, cx)
                .text_color(hsla(palette.muted))
                .child(labels::practice_items(known.practice_items))
                .children((!known.shows_up.is_empty()).then_some(quiz)),
        )
    }

    fn quiz_on_the_concept(&self, cx: &mut Context<BrainMap>) {
        let Some(picked) = &self.graph.picked else {
            return;
        };
        let places = picked.known.as_ref().map(|known| &known.shows_up);
        let mut places = places.into_iter().flatten();
        let has_a_folder = |place: &&WhereItShowsUp| self.folder_of(&place.repo, cx).is_some();
        if let Some(repo) = places.find(has_a_folder).map(|place| place.repo.clone()) {
            let prompt = labels::ask_for_a_quiz(&visible(&picked.name));
            self.start_with(&repo, prompt, cx);
        }
    }

    pub(super) fn small_concept_card(&self, cx: &Context<BrainMap>) -> Option<Div> {
        let picked = self.graph.picked.as_ref()?;
        let palette = cx.palette();
        let known = picked.known.as_ref();
        let says = known.map(|known| {
            let never_read = known.shows_up.iter().filter(|place| place.level == 0);
            let count = |places: usize| u32::try_from(places).unwrap_or(u32::MAX);
            let files = count(known.shows_up.len());
            labels::where_it_is(files, count(never_read.count()), known.practice_items)
        });
        let bridge = self.graph.bridge_of_the_picked();
        let quiz = button("quiz-me", labels::QUIZ_ME_SHORT, ButtonKind::Secondary, cx)
            .debug_selector(|| "quiz-me".to_string())
            .on_click(cx.listener(|page, _, _, cx| page.quiz_on_the_concept(cx)));
        let has_a_place = known.is_some_and(|known| !known.shows_up.is_empty());
        let show_me = bridge.clone().map(|bridge| self.show_me(bridge, cx));
        let later = bridge.map(|bridge| self.later(bridge, cx));
        let close = text_button(div().id("close-the-card"), labels::ESC_CLOSES, cx)
            .debug_selector(|| "close-the-card".to_string())
            .text_role(TextRole::Small, cx)
            .text_color(hsla(palette.muted))
            .on_click(cx.listener(|page, _, _, cx| page.pick_nothing(cx)))
            .child(labels::ESC_CLOSES);
        Some(
            over_the_graph(card_box("small-concept-card", cx), cx)
                .absolute()
                .left(px(IN_FROM_THE_EDGE))
                .right(px(IN_FROM_THE_EDGE))
                .bottom(px(IN_FROM_THE_EDGE))
                .px(px(14.))
                .py(px(10.))
                .border_color(hsla(palette.border_strong))
                .child(self.title_of_the_concept(picked, TextRole::Heading, div().child(close), cx))
                .children(says.map(|says| sentence(says, cx).mt(px(5.))))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .mt(px(7.))
                        .children(show_me)
                        .children(has_a_place.then_some(quiz))
                        .children(later),
                ),
        )
    }
}

fn places(picked: &PickedConcept, cx: &App) -> Option<Div> {
    let places = &picked.known.as_ref()?.shows_up;
    if places.is_empty() {
        return None;
    }
    let muted = hsla(cx.palette().muted);
    let rows = places.iter().map(|place| {
        let known = if place.level == 0 {
            div()
                .text_role(TextRole::Small, cx)
                .text_color(muted)
                .child(labels::NEVER_READ_THIS_ONE)
        } else {
            dots(place.level, cx)
        };
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .h(px(24.))
            .child(repo_badge(&place.repo.0, BadgeSize::Medium, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_role(TextRole::Mono, cx)
                    .child(labels::end_of_a_path(&visible(&place.path))),
            )
            .child(known.flex_none())
    });
    Some(
        div()
            .flex()
            .flex_col()
            .mt(px(14.))
            .child(
                div()
                    .mb(px(3.))
                    .text_role(TextRole::Section, cx)
                    .text_color(muted)
                    .child(labels::WHERE_IT_SHOWS_UP),
            )
            .children(rows),
    )
}
