use gpui::prelude::FluentBuilder;
use gpui::{
    Anchor, AnyElement, App, Context, Div, Entity, Focusable, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Stateful, StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::input::{Enter, Input, InputState};
use tako_protocol::schedule::CronRead;
use tako_terminal::visible;

use super::new::{Field, FormMenu, NewSchedule, When};
use super::{SchedulesPage, labels};
use crate::focus::stays_inside;
use crate::parts::button::text_button;
use crate::parts::dialog::dialog_box;
use crate::parts::dropdown::dropdown;
use crate::parts::menu::under_a_control_in_a_dialog;
use crate::parts::question::from_anywhere;
use crate::parts::repo_badge::{BadgeSize, name_of_repo, repo_badge};
use crate::pull_requests::draw::{gray_button, main_button, note, other_button};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const WIDTH: f32 = 568.;
const FIELD_HEIGHT: f32 = 32.;
const SEGMENT_HEIGHT: f32 = 26.;
const TIME_WIDTH: f32 = 66.;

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
            field("name-of-a-schedule", &form.name, TextRole::Body, window, cx),
            cx,
        );
        let command = field(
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
                let has_no_menu = page.form.as_ref().is_some_and(|form| form.menu.is_none());
                if event.keystroke.key == "escape" && has_no_menu {
                    cx.stop_propagation();
                    page.close_the_form(window, cx);
                }
            }))
            .child(head)
            .child(name.children(trouble(form, Field::Name, cx)))
            .child(command.children(trouble(form, Field::Command, cx)))
            .child(self.when_fields(form, window, cx))
            .child(self.where_fields(form, window, cx))
            .children(trouble(form, Field::Whole, cx))
            .child(answers(form, cx));
        Some(from_anywhere("schedule-form-scrim", dialog, window, cx))
    }

    fn when_fields(&self, form: &NewSchedule, window: &Window, cx: &Context<SchedulesPage>) -> Div {
        let segments = When::ALL.map(|when| segment(when, form.when == when, cx));
        let segments = div()
            .flex()
            .flex_none()
            .p(px(3.))
            .rounded(px(8.))
            .bg(hsla(cx.palette().border))
            .children(segments);
        let word = |word: &'static str| note(word, cx.palette().muted, cx).flex_none();
        let time = || {
            field("time-of-a-schedule", &form.time, TextRole::Mono, window, cx)
                .flex_none()
                .w(px(TIME_WIDTH))
        };
        let row = div().flex().items_center().gap(px(8.)).child(segments);
        let row = match form.when {
            When::Hour => row,
            When::Day => row.child(word(labels::AT)).child(time()),
            When::Week => row
                .child(word(labels::ON))
                .child(self.day_dropdown(form, cx))
                .child(word(labels::AT))
                .child(time()),
            When::Cron => row.child(
                field("cron-of-a-schedule", &form.cron, TextRole::Mono, window, cx).flex_1(),
            ),
        };
        labeled(labels::WHEN, row, cx)
            .children(self.what_tako_reads(form, cx))
            .children(trouble(form, Field::When, cx))
    }

    fn what_tako_reads(&self, form: &NewSchedule, cx: &App) -> Option<Div> {
        let palette = cx.palette();
        let (id, text, color) = match form.read.as_ref()? {
            CronRead::Runs { when, next } => (
                "when-it-runs",
                labels::when_it_runs(when, next, &self.now()),
                palette.tako_blue_text,
            ),
            CronRead::Wrong { message } => ("wrong-cron-line", visible(message), palette.soon),
        };
        Some(note(text, color, cx).debug_selector(move || id.to_string()))
    }

    fn day_dropdown(&self, form: &NewSchedule, cx: &Context<SchedulesPage>) -> Div {
        let day = labels::DAYS[form.weekday];
        let button = dropdown("day-of-the-week", day, cx)
            .debug_selector(|| "day-of-the-week".to_string())
            .h(px(FIELD_HEIGHT));
        let menu = match &form.menu {
            Some(FormMenu::Days { menu, .. }) => Some(menu.clone()),
            _ => None,
        };
        let button = match menu {
            Some(_) => button,
            None => {
                button.on_click(cx.listener(|page, _, window, cx| page.open_the_days(window, cx)))
            }
        };
        div()
            .relative()
            .flex_none()
            .child(button)
            .children(menu.map(|menu| under_a_control_in_a_dialog(menu, Anchor::TopLeft)))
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
                    field(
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
        let menu = match &form.menu {
            Some(FormMenu::Places { menu, .. }) => Some(menu.clone()),
            _ => None,
        };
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

fn labeled(label: &'static str, content: impl IntoElement, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(
            div()
                .text_role(TextRole::Button, cx)
                .text_color(hsla(cx.palette().muted))
                .child(label),
        )
        .child(content)
}

fn field(
    id: &'static str,
    input: &Entity<InputState>,
    role: TextRole,
    window: &Window,
    cx: &App,
) -> Div {
    let palette = cx.palette();
    let border = if input.focus_handle(cx).is_focused(window) {
        palette.active
    } else {
        palette.border_strong
    };
    div()
        .debug_selector(move || id.to_string())
        .flex()
        .items_center()
        .min_w_0()
        .h(px(FIELD_HEIGHT))
        .rounded(px(6.))
        .border_1()
        .border_color(hsla(border))
        .bg(hsla(palette.background))
        .text_color(hsla(palette.text))
        .child(Input::new(input).appearance(false).text_role(role, cx))
}

fn trouble(form: &NewSchedule, field: Field, cx: &App) -> Option<Div> {
    let why = form.trouble_with(field)?;
    Some(
        note(why.to_string(), cx.palette().error, cx)
            .debug_selector(|| "cant-create-the-schedule".to_string()),
    )
}

fn segment(when: When, is_picked: bool, cx: &Context<SchedulesPage>) -> Stateful<Div> {
    let palette = cx.palette();
    let (role, color) = if is_picked {
        (TextRole::Button, palette.text)
    } else {
        (TextRole::Detail, palette.muted)
    };
    text_button(div().id(when.id()), when.label(), cx)
        .debug_selector(move || when.id().to_string())
        .flex()
        .items_center()
        .h(px(SEGMENT_HEIGHT))
        .px(px(9.))
        .rounded(px(6.))
        .text_role(role, cx)
        .text_color(hsla(color))
        .when(is_picked, |segment| {
            segment.bg(hsla(palette.background)).shadow_sm()
        })
        .on_click(cx.listener(move |page, _, _, cx| page.pick_when(when, cx)))
        .child(when.label())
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
