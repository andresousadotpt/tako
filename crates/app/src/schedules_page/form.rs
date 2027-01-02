use gpui::{
    Anchor, AnyElement, App, Context, Div, InteractiveElement, KeyDownEvent, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::input::Enter;

use super::new::{Field, NewSchedule};
use super::{SchedulesPage, labels};
use crate::focus::stays_inside;
use crate::parts::dialog::dialog_box;
use crate::parts::dropdown::dropdown;
use crate::parts::field::{FIELD_HEIGHT, labeled, one_line};
use crate::parts::menu::under_a_control_in_a_dialog;
use crate::parts::question::from_anywhere;
use crate::parts::repo_badge::{BadgeSize, name_of_repo, repo_badge};
use crate::pull_requests::draw::{gray_button, main_button, note, other_button};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const WIDTH: f32 = 568.;

impl SchedulesPage {
    pub(super) fn form_dialog(
        &self,
        window: &Window,
        cx: &Context<SchedulesPage>,
    ) -> Option<AnyElement> {
        let form = self.form.as_ref()?;
        let palette = cx.palette();
        let name = labeled(
            labels::NAME,
            one_line("name-of-a-schedule", &form.name, TextRole::Body, window, cx),
            cx,
        );
        let command = one_line(
            "command-of-a-schedule",
            &form.command,
            TextRole::Mono,
            window,
            cx,
        );
        let command = labeled(labels::COMMAND, command, cx);
        let head = div()
            .flex()
            .flex_col()
            .gap(px(7.))
            .child(
                div()
                    .text_role(TextRole::SectionTitle, cx)
                    .text_color(hsla(palette.text))
                    .child(labels::NEW_SCHEDULE),
            )
            .child(note(labels::COSTS_NO_TOKENS, palette.muted, cx));
        let dialog = stays_inside(dialog_box("schedule-form", WIDTH, cx), &form.focus)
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
            .child(head)
            .child(name.children(trouble(form, Field::Name, cx)))
            .child(command.children(trouble(form, Field::Command, cx)))
            .child(self.when_fields(form, cx))
            .child(self.where_fields(form, window, cx))
            .children(trouble(form, Field::Whole, cx))
            .child(answers(form, cx));
        Some(from_anywhere("schedule-form-scrim", dialog, window, cx))
    }

    fn when_fields(&self, form: &NewSchedule, cx: &Context<SchedulesPage>) -> Div {
        labeled(labels::WHEN, form.times.clone(), cx).children(trouble(form, Field::When, cx))
    }

    fn where_fields(
        &self,
        form: &NewSchedule,
        window: &Window,
        cx: &Context<SchedulesPage>,
    ) -> Div {
        let muted = cx.palette().muted;
        let row = div()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(self.place_dropdown(form, cx));
        let row = match &form.place {
            Some(_) => row.child(note(labels::SHARED_WITH_YOUR_TEAM, muted, cx)),
            None => row
                .child(note(labels::RUNS_IN, muted, cx).flex_none())
                .child(
                    one_line(
                        "folder-of-a-schedule",
                        &form.folder,
                        TextRole::Mono,
                        window,
                        cx,
                    )
                    .flex_1(),
                ),
        };
        labeled(labels::WHERE, row, cx).children(trouble(form, Field::Folder, cx))
    }

    fn place_dropdown(&self, form: &NewSchedule, cx: &Context<SchedulesPage>) -> Div {
        let shown = match &form.place {
            Some(place) => div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(repo_badge(&place.repo.0, BadgeSize::Small, cx))
                .child(name_of_repo(&place.repo, cx)),
            None => div().child(labels::ONLY_FOR_ME),
        };
        let button = dropdown("place-of-a-schedule", shown, cx)
            .debug_selector(|| "place-of-a-schedule".to_string())
            .h(px(FIELD_HEIGHT));
        let menu = form.menu.as_ref().map(|open| open.menu.clone());
        let button = match menu {
            Some(_) => button,
            None => {
                button.on_click(cx.listener(|page, _, window, cx| page.open_the_places(window, cx)))
            }
        };
        div()
            .relative()
            .flex_none()
            .child(button)
            .children(menu.map(|menu| under_a_control_in_a_dialog(menu, Anchor::TopLeft)))
    }
}

fn trouble(form: &NewSchedule, field: Field, cx: &App) -> Option<Div> {
    let why = form.trouble_with(field)?;
    Some(
        note(why.to_string(), cx.palette().error, cx)
            .debug_selector(|| "cant-create-the-schedule".to_string()),
    )
}

fn answers(form: &NewSchedule, cx: &Context<SchedulesPage>) -> Div {
    let cancel = other_button("cancel-the-schedule", labels::CANCEL, cx)
        .on_click(cx.listener(|page, _, window, cx| page.close_the_form(window, cx)));
    let create = if form.can_be_created(cx) {
        main_button("create-the-schedule", labels::CREATE, cx)
            .on_click(cx.listener(|page, _, window, cx| page.create(window, cx)))
    } else {
        gray_button("create-the-schedule", labels::CREATE, cx)
    };
    div()
        .flex()
        .items_center()
        .justify_end()
        .gap_2()
        .child(cancel)
        .child(create)
}
