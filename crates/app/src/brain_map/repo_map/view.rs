use gpui::{
    AnyElement, Context, Div, InteractiveElement, IntoElement, ParentElement, Stateful,
    StatefulInteractiveElement, Styled, div, px,
};
use tako_protocol::learner::{CountedLines, LearnerMapResult};
use tako_protocol::storage::RepoId;
use tako_terminal::visible;

use super::super::area::card::mono_title;
use super::super::area::is_a_folder;
use super::super::trouble::Cant;
use super::super::view::{Room, beside_the_card, card_box, sentence};
use super::super::{BrainMap, Part};
use super::{RepoMap, TOP};
use crate::labels::brain_map as labels;
use crate::parts::button::text_button;
use crate::parts::repo_badge::name_of_repo;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

impl RepoMap {
    pub fn headline(&self, room: Room) -> String {
        let Some(map) = self.drawn() else {
            return String::new();
        };
        match &map.counted {
            CountedLines::Counting => labels::COUNTING.to_string(),
            CountedLines::CantCount { .. } => String::new(),
            CountedLines::Counted => {
                let arms = labels::arms_wrote(map.unread_percent).filter(|_| room.is_wide);
                let parts = [Some(labels::how_much_you_know(map)), arms];
                let parts: Vec<String> = parts.into_iter().flatten().collect();
                parts.join(" ")
            }
        }
    }
}

impl BrainMap {
    pub(in super::super) fn repo_map(&self, room: Room, cx: &Context<BrainMap>) -> Div {
        let map = match &self.map.drawn {
            Part::NotRead => return div(),
            Part::Failed(why) => {
                return self.trouble(Cant::Draw, why, cx).w(px(room.map));
            }
            Part::Read(map) => map,
        };
        let is_all_new = self.map.is_all_new();
        let new = self.repo_on_the_map().filter(|_| is_all_new);
        let card = self.area_card(cx);
        let card = card.or_else(|| Some(self.new_repo_card(new?, cx)));
        let shows_the_card_instead = !room.is_wide && self.area.picked.is_some();
        let list = (!shows_the_card_instead).then(|| self.list(map, room, cx));
        let column = div()
            .children(self.cant_save(map, cx))
            .children(self.boxes_and_what_they_mean(map, room, cx));
        let list = list.filter(|_| matches!(map.counted, CountedLines::Counted));
        if matches!(map.counted, CountedLines::Counting) {
            return beside_the_card(column, None, room);
        }
        if room.is_wide {
            beside_the_card(column.children(list), card, room)
        } else {
            let card = card.map(|card| card.mt(px(16.)));
            beside_the_card(column.children(card).children(list), None, room)
        }
    }

    fn cant_save(&self, map: &LearnerMapResult, cx: &Context<BrainMap>) -> Option<Div> {
        let why = map.cant_save.as_ref()?;
        let shows = sentence(labels::SHOWS_WHAT_WAS_SAVED, cx)
            .mt(px(16.))
            .mb(px(16.))
            .text_color(hsla(cx.palette().muted));
        let trouble = self.trouble(Cant::Save, why, cx);
        Some(div().child(trouble).child(shows))
    }

    fn boxes_and_what_they_mean(
        &self,
        map: &LearnerMapResult,
        room: Room,
        cx: &Context<BrainMap>,
    ) -> Vec<AnyElement> {
        match &map.counted {
            CountedLines::Counting => vec![
                self.crumbs(cx).into_any_element(),
                super::boxes::empty(cx).into_any_element(),
            ],
            CountedLines::CantCount { why } => {
                let is_in_a_folder = self.map.folder != TOP;
                let crumbs = is_in_a_folder.then(|| self.crumbs(cx).mt(px(16.)));
                let trouble = self.trouble(Cant::Count, why, cx);
                let crumbs = crumbs.map(IntoElement::into_any_element);
                [trouble.into_any_element()]
                    .into_iter()
                    .chain(crumbs)
                    .chain([self.same_size(map, cx).into_any_element()])
                    .collect()
            }
            CountedLines::Counted => vec![
                self.crumbs(cx).into_any_element(),
                self.boxes(map, room, cx).into_any_element(),
                super::boxes::legend(cx).into_any_element(),
            ],
        }
    }

    fn crumbs(&self, cx: &Context<BrainMap>) -> Div {
        let palette = cx.palette();
        let name = self.repo_on_the_map().map(|repo| name_of_repo(repo, cx));
        let folder = &self.map.folder;
        let mut crumbs = vec![self.crumb(0, name.unwrap_or_default(), TOP, cx)];
        let ends = folder.match_indices('/').map(|(slash, _)| slash + 1);
        let mut start = 0;
        for (place, end) in ends.enumerate() {
            crumbs.push(self.crumb(place + 1, visible(&folder[start..end]), &folder[..end], cx));
            start = end;
        }
        let crumbs = crumbs.into_iter().enumerate().map(|(place, crumb)| {
            let arrow = (place > 0).then(|| div().text_color(hsla(palette.muted)).child("›"));
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .children(arrow)
                .child(crumb)
        });
        let picked = self.area.picked.as_ref();
        let hint = picked.filter(|picked| is_a_folder(&picked.area.path));
        let hint = hint.map(|_| {
            div()
                .ml(px(8.))
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.muted))
                .child(labels::CLICK_IT_AGAIN)
        });
        div()
            .debug_selector(|| "crumbs".to_string())
            .flex()
            .flex_none()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .mb(px(14.))
            .text_role(TextRole::Body, cx)
            .children(crumbs)
            .children(hint)
    }

    fn crumb(
        &self,
        place: usize,
        name: String,
        folder: &str,
        cx: &Context<BrainMap>,
    ) -> Stateful<Div> {
        let palette = cx.palette();
        let is_here = self.map.folder == folder;
        let color = if is_here {
            palette.text
        } else {
            palette.tako_blue_text
        };
        let folder = folder.to_string();
        text_button(div().id(("crumb", place)), name.clone(), cx)
            .debug_selector(move || format!("crumb-{place}"))
            .text_color(hsla(color))
            .on_click(cx.listener(move |page, _, window, cx| {
                page.open_the_folder(folder.clone(), window, cx);
            }))
            .child(name)
    }

    fn new_repo_card(&self, repo: &RepoId, cx: &Context<BrainMap>) -> Div {
        let name = name_of_repo(repo, cx);
        card_box("new-repo-card", cx)
            .child(mono_title(name.clone(), cx))
            .child(sentence(labels::ALL_NEW, cx).mt(px(8.)))
            .child(self.tour_button(repo.clone(), &name, cx).mt(px(16.)))
            .child(
                sentence(labels::OR_CLICK_A_BOX, cx)
                    .mt(px(16.))
                    .text_color(hsla(cx.palette().muted)),
            )
            .child(
                sentence(labels::I_KNOW_THIS, cx)
                    .mt(px(3.))
                    .text_color(hsla(cx.palette().tako_blue_text)),
            )
    }
}
