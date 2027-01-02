use gpui::prelude::FluentBuilder;
use gpui::{
    Anchor, AnyElement, App, Context, Div, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::input::Enter;

use super::{Field, NewBot, Pick};
use crate::bots_page::{BotsPage, labels};
use crate::focus::stays_inside;
use crate::parts::button::text_button;
use crate::parts::dialog::dialog_box;
use crate::parts::dropdown::dropdown;
use crate::parts::field::{FIELD_HEIGHT, labeled, one_line, several_lines};
use crate::parts::menu::under_a_control_in_a_dialog;
use crate::parts::question::from_anywhere;
use crate::parts::repo_badge::{BadgeSize, name_of_repo, repo_badge};
use crate::pull_requests::draw::{blue_text, gray_button, main_button, note, other_button};
use crate::repo_place::RepoPlace;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub(in crate::bots_page) const WIDTH: f32 = 568.;

impl BotsPage {
    pub(in crate::bots_page) fn form_dialog(
        &self,
        window: &Window,
        cx: &Context<BotsPage>,
    ) -> Option<AnyElement> {
        let form = self.form.as_ref()?;
        let palette = cx.palette();
        let goal = several_lines("goal-of-a-bot", &form.goal, window, cx);
        let goal = labeled(labels::GOAL, goal, cx)
            .children(form.hint.map(|hint| {
                note(hint, palette.soon, cx).debug_selector(|| "hint-of-an-idea".to_string())
            }))
            .children(trouble(form, Field::Goal, cx));
        let name = one_line("name-of-a-bot", &form.name, TextRole::Body, window, cx);
        let cant_be = self.why_the_name_cant_be(form, cx);
        let name = labeled(labels::NAME, name, cx)
            .children(cant_be.map(|why| {
                note(why, palette.soon, cx).debug_selector(|| "name-cant-be".to_string())
            }))
            .children(trouble(form, Field::Name, cx));
        let trigger = labeled(labels::WHAT_STARTS_IT, form.trigger.clone(), cx).children(trouble(
            form,
            Field::Trigger,
            cx,
        ));
        let dialog = stays_inside(dialog_box("bot-form", WIDTH, cx), &form.focus)
            .track_focus(&form.focus)
            .on_action(cx.listener(|page, _: &Enter, window, cx| page.create(window, cx)))
            .on_key_down(cx.listener(|page, event: &KeyDownEvent, window, cx| {
                let form = page.form.as_ref();
                let has_no_menu = form.is_some_and(|form| !form.has_a_menu(cx));
                if event.keystroke.key == "escape" && has_no_menu {
                    cx.stop_propagation();
                    page.close_the_form(window, cx);
                }
            }))
            .child(title(
                labels::NEW_BOT.to_string(),
                labels::WHAT_A_BOT_DOES,
                cx,
            ))
            .child(goal)
            .child(name)
            .child(trigger)
            .child(self.where_fields(form, cx))
            .children(trouble(form, Field::Whole, cx))
            .child(self.answers_of_the_form(form, cx));
        Some(from_anywhere("bot-form-scrim", dialog, window, cx))
    }

    fn where_fields(&self, form: &NewBot, cx: &Context<BotsPage>) -> Div {
        let palette = cx.palette();
        let row = div()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(self.whose_dropdown(form, cx))
            .map(|row| match &form.shared_in {
                Some(_) => row.child(note(labels::SHARED_WITH_YOUR_TEAM, palette.muted, cx)),
                None => row
                    .child(note(labels::IT_WORKS_IN, palette.muted, cx).flex_none())
                    .child(self.where_it_works(form, cx)),
            });
        let needs_a_repo = form.needs_a_repo(cx).then(|| {
            note(labels::PICK_A_REPO, palette.soon, cx)
                .debug_selector(|| "needs-a-repo".to_string())
        });
        labeled(labels::WHERE, row, cx)
            .children(needs_a_repo)
            .children(trouble(form, Field::Repo, cx))
    }

    fn whose_dropdown(&self, form: &NewBot, cx: &Context<BotsPage>) -> Div {
        let shown = match &form.shared_in {
            Some(place) => badge_and_name(place, cx),
            None => div().child(labels::ONLY_FOR_ME),
        };
        let button = dropdown("whose-bot", shown, cx)
            .debug_selector(|| "whose-bot".to_string())
            .h(px(FIELD_HEIGHT));
        let menu = form.menu.as_ref();
        let menu = menu.filter(|menu| menu.pick == Pick::WhoseBot);
        let button =
            match menu {
                Some(_) => button,
                None => button.on_click(cx.listener(|page, _, window, cx| {
                    page.open_the_places(Pick::WhoseBot, window, cx)
                })),
            };
        with_the_menu(button, menu.map(|open| open.menu.clone()))
    }

    fn where_it_works(&self, form: &NewBot, cx: &Context<BotsPage>) -> Div {
        let palette = cx.palette();
        if let Some(place) = &form.works_in {
            let remove = text_button(div().id("remove-the-repo"), labels::REMOVE_THE_REPO, cx)
                .debug_selector(|| "remove-the-repo".to_string())
                .text_color(hsla(palette.muted))
                .child("×")
                .on_click(cx.listener(|page, _, _, cx| page.works_in_no_repo(cx)));
            return badge_and_name(place, cx)
                .flex_none()
                .h(px(FIELD_HEIGHT))
                .px(px(10.))
                .rounded(px(6.))
                .border_1()
                .border_color(hsla(palette.border_strong))
                .text_color(hsla(palette.text))
                .child(remove.pl(px(8.)));
        }
        let menu = form.menu.as_ref();
        let menu = menu.filter(|menu| menu.pick == Pick::WhereItWorks);
        let add = blue_text("add-a-repo", labels::PLUS_REPO, cx);
        let add = match menu {
            Some(_) => add,
            None => add.on_click(cx.listener(|page, _, window, cx| {
                page.open_the_places(Pick::WhereItWorks, window, cx)
            })),
        };
        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(note(labels::NO_REPO, palette.text, cx))
            .child(with_the_menu(add, menu.map(|open| open.menu.clone())))
    }

    fn answers_of_the_form(&self, form: &NewBot, cx: &Context<BotsPage>) -> Div {
        let cancel = other_button("cancel-the-bot", labels::CANCEL, cx)
            .on_click(cx.listener(|page, _, window, cx| page.close_the_form(window, cx)));
        let create = if self.can_create(form, cx) {
            main_button("create-the-bot", labels::CREATE, cx)
                .on_click(cx.listener(|page, _, window, cx| page.create(window, cx)))
        } else {
            gray_button("create-the-bot", labels::CREATE, cx)
        };
        answers().child(cancel).child(create)
    }
}

pub(in crate::bots_page) fn answers() -> Div {
    div().flex().items_center().justify_end().gap_2()
}

pub(in crate::bots_page) fn title(title: String, says: &'static str, cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .flex_col()
        .gap(px(7.))
        .child(
            div()
                .text_role(TextRole::SectionTitle, cx)
                .text_color(hsla(palette.text))
                .child(title),
        )
        .child(note(says, palette.muted, cx))
}

fn with_the_menu(button: impl IntoElement, menu: Option<impl IntoElement>) -> Div {
    div()
        .relative()
        .flex_none()
        .child(button)
        .children(menu.map(|menu| under_a_control_in_a_dialog(menu, Anchor::TopLeft)))
}

fn badge_and_name(place: &RepoPlace, cx: &App) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .child(repo_badge(&place.repo.0, BadgeSize::Small, cx))
        .child(name_of_repo(&place.repo, cx))
}

fn trouble(form: &NewBot, field: Field, cx: &App) -> Option<Div> {
    let why = form.trouble_with(field)?;
    Some(
        note(why.to_string(), cx.palette().error, cx)
            .debug_selector(|| "cant-create-the-bot".to_string()),
    )
}
