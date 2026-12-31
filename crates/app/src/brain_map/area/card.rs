use gpui::{
    AnyElement, App, Context, Div, InteractiveElement, IntoElement, ParentElement, Stateful,
    StatefulInteractiveElement, Styled, div, px,
};
use tako_protocol::learner::MapArea;
use tako_protocol::storage::RepoId;
use tako_terminal::visible;

use super::super::repo_map::list::dots;
use super::super::view::{card_box, sentence};
use super::super::{BrainMap, BrainMapEvent};
use super::{Picked, is_a_folder};
use crate::labels::brain_map as labels;
use crate::parts::button::{ButtonKind, button, text_button};
use crate::parts::repo_badge::name_of_repo;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const TITLE: f32 = 14.;
const KNOWN_FROM: u8 = 4;

pub(in super::super) fn mono_title(text: String, cx: &App) -> Div {
    div()
        .text_role(TextRole::Mono, cx)
        .text_size(px(TITLE))
        .line_height(px(18.))
        .child(text)
}

fn wide_button(id: &'static str, label: &'static str, kind: ButtonKind, cx: &App) -> Stateful<Div> {
    button(id, label, kind, cx)
        .debug_selector(move || id.to_string())
        .w_full()
        .h(px(32.))
        .justify_center()
}

impl BrainMap {
    pub(in super::super) fn area_card(&self, cx: &Context<BrainMap>) -> Option<Div> {
        let picked = self.area.picked.as_ref()?;
        Some(if picked.area.level >= KNOWN_FROM {
            self.known_card(picked, cx)
        } else {
            self.card_to_learn_from(picked, cx)
        })
    }

    fn known_card(&self, picked: &Picked, cx: &Context<BrainMap>) -> Div {
        let area = &picked.area;
        let known = picked.known.as_ref();
        let last_proven = known.and_then(|known| known.last_proven.as_deref());
        let check_is_due = known.is_some_and(|known| known.check_is_due);
        let practice_items = known.map_or(0, |known| known.practice_items);
        let says = labels::proven(labels::level(area), last_proven);
        let due = check_is_due.then(|| sentence(labels::A_CHECK_IS_DUE, cx).mt(px(14.)));
        card_box("area-card", cx)
            .child(mono_title(visible(&area.path), cx))
            .child(sentence(says, cx).mt(px(12.)))
            .child(dots(area.level, cx).mt(px(16.)))
            .children(due)
            .children(self.high_stakes_box(area, cx))
            .child(
                sentence(labels::how_large_with_practice(area, practice_items), cx)
                    .mt(px(9.))
                    .text_color(hsla(cx.palette().muted)),
            )
            .children(self.open_in_the_editor(picked, cx))
            .children(self.undo(picked, cx))
    }

    fn card_to_learn_from(&self, picked: &Picked, cx: &Context<BrainMap>) -> Div {
        let area = &picked.area;
        let repo = name_of_repo(&picked.repo, cx);
        let place = labels::path_in_repo(&visible(&area.path), &repo);
        let card = card_box("area-card", cx)
            .child(mono_title(visible(&area.path), cx))
            .child(sentence(labels::what_it_holds(area), cx).mt(px(8.)));
        let card = if area.level > 0 {
            card.child(sentence(labels::proven(labels::GETTING_THERE, None), cx).mt(px(3.)))
                .child(dots(area.level, cx).mt(px(12.)))
        } else if area.you_opened_one {
            card
        } else {
            let never = if is_a_folder(&area.path) {
                labels::YOU_NEVER_OPENED_ONE
            } else {
                labels::YOU_NEVER_OPENED_IT
            };
            card.child(sentence(never, cx).mt(px(3.)))
        };
        let quiz = labels::ask_for_a_quiz(&place);
        let repo = picked.repo.clone();
        card.children(self.high_stakes_box(area, cx))
            .child(
                self.tour_button(picked.repo.clone(), &place, cx)
                    .mt(px(14.)),
            )
            .child(
                wide_button("quiz-me", labels::QUIZ_ME, ButtonKind::Secondary, cx)
                    .mt(px(8.))
                    .on_click(
                        cx.listener(move |page, _, _, cx| page.start_with(&repo, quiz.clone(), cx)),
                    ),
            )
            .children(self.open_in_the_editor(picked, cx))
            .child(self.i_know_this(area, cx))
    }

    fn high_stakes_box(&self, area: &MapArea, cx: &App) -> Option<Div> {
        let palette = cx.palette();
        area.is_high_stakes.then(|| {
            div()
                .debug_selector(|| "high-stakes".to_string())
                .mt(px(13.))
                .px(px(10.))
                .py(px(7.))
                .rounded(px(6.))
                .bg(hsla(palette.soon_box))
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.soon))
                .child(labels::HIGH_STAKES_ASKS)
        })
    }

    pub(in super::super) fn tour_button(
        &self,
        repo: RepoId,
        place: &str,
        cx: &Context<BrainMap>,
    ) -> Stateful<Div> {
        let prompt = labels::ask_for_a_tour(place);
        wide_button("take-a-tour", labels::TAKE_A_TOUR, ButtonKind::Primary, cx)
            .on_click(cx.listener(move |page, _, _, cx| page.start_with(&repo, prompt.clone(), cx)))
    }

    pub(in super::super) fn start_with(
        &self,
        repo: &RepoId,
        prompt: String,
        cx: &mut Context<BrainMap>,
    ) {
        if let Some(folder) = self.folder_of(repo, cx) {
            cx.emit(BrainMapEvent::StartWith { folder, prompt });
        }
    }

    fn open_in_the_editor(&self, picked: &Picked, cx: &Context<BrainMap>) -> Option<AnyElement> {
        let repo = picked.repo.clone();
        let path = picked.area.path.clone();
        if is_a_folder(&path) {
            return None;
        }
        let link = self
            .link("open-in-the-editor", labels::OPEN_IN_THE_EDITOR, cx)
            .mt(px(10.))
            .on_click(cx.listener(move |_, _, _, cx| {
                cx.emit(BrainMapEvent::OpenInTheEditor {
                    repo: repo.clone(),
                    path: path.clone(),
                });
            }));
        Some(link.into_any_element())
    }

    fn link(&self, id: &'static str, label: &'static str, cx: &App) -> Stateful<Div> {
        text_button(div().id(id), label, cx)
            .debug_selector(move || id.to_string())
            .self_start()
            .text_role(TextRole::Body, cx)
            .text_color(hsla(cx.palette().tako_blue_text))
            .child(label)
    }

    fn i_know_this(&self, area: &MapArea, cx: &Context<BrainMap>) -> Div {
        let palette = cx.palette();
        let link = self
            .link("i-know-this", labels::I_KNOW_THIS, cx)
            .on_click(cx.listener(|page, _, _, cx| page.mark_as_known(false, cx)));
        div()
            .flex()
            .flex_col()
            .gap(px(7.))
            .mt(px(16.))
            .child(link)
            .child(
                div()
                    .text_role(TextRole::Detail, cx)
                    .text_color(hsla(palette.muted))
                    .child(labels::marks_its_files(area)),
            )
            .children(self.cant_mark(cx))
    }

    fn undo(&self, picked: &Picked, cx: &Context<BrainMap>) -> Option<Div> {
        self.area.you_said_so(picked).then(|| {
            let undo = self
                .link("undo", labels::UNDO, cx)
                .on_click(cx.listener(|page, _, _, cx| page.mark_as_known(true, cx)));
            div()
                .flex()
                .flex_col()
                .mt(px(12.))
                .gap(px(4.))
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .child(
                            sentence(labels::YOU_SAID_SO, cx).text_color(hsla(cx.palette().muted)),
                        )
                        .child(undo),
                )
                .children(self.cant_mark(cx))
        })
    }

    fn cant_mark(&self, cx: &App) -> Option<Div> {
        let why = self.area.cant_mark.as_ref()?;
        let why = sentence(visible(why), cx).text_color(hsla(cx.palette().error));
        Some(why.debug_selector(|| "cant-mark".to_string()))
    }
}
