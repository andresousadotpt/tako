use gpui::{
    Anchor, AnyElement, App, Context, Div, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Stateful, StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::input::{Enter, Input};
use tako_protocol::definition::{DefinitionKind, NewDefinitionPlace};
use tako_terminal::visible;

use super::new_file::NewFile;
use super::{ArmsPage, MenuOf, labels};
use crate::focus::stays_inside;
use crate::parts::button::text_button;
use crate::parts::dialog::{dialog_box, title_line};
use crate::parts::dropdown::dropdown;
use crate::parts::question::from_anywhere;
use crate::pull_requests::draw::{gray_button, main_button, note, other_button};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const WIDTH: f32 = 616.;
const FIELD_HEIGHT: f32 = 32.;

impl ArmsPage {
    pub(super) fn form(&self, window: &Window, cx: &Context<ArmsPage>) -> Option<AnyElement> {
        let form = self.form.as_ref()?;
        let palette = cx.palette();
        let title = match form.kind {
            DefinitionKind::Arm => labels::NEW_ARM,
            DefinitionKind::Loop => labels::NEW_LOOP,
        };
        let trouble = form.trouble.as_ref().map(|trouble| {
            note(visible(trouble), palette.error, cx)
                .debug_selector(|| "cant-create-the-file".to_string())
        });
        let field = div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(note(labels::NAME, palette.muted, cx))
            .child(name_field(form, cx))
            .children(trouble);
        let dialog = stays_inside(dialog_box("new-file", WIDTH, cx), &form.focus)
            .track_focus(&form.focus)
            .on_key_down(cx.listener(|page, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" && page.menu.is_none() {
                    cx.stop_propagation();
                    page.close_form(window, cx);
                }
            }))
            .child(title_line(cx).child(title))
            .child(field)
            .child(self.place_cards(form, cx))
            .child(self.what_it_starts_with(form, cx))
            .child(answers(form, cx));
        Some(from_anywhere("new-file-scrim", dialog, window, cx))
    }

    fn place_cards(&self, form: &NewFile, cx: &Context<ArmsPage>) -> Div {
        let folder = match form.kind {
            DefinitionKind::Arm => "arms",
            DefinitionKind::Loop => "loops",
        };
        let place_card = |id, name: String, line: String, place: NewDefinitionPlace| {
            card(id, name, line, form.place == place, cx)
                .on_click(cx.listener(move |page, _, _, cx| page.put_it_in(place.clone(), cx)))
        };
        let yours = place_card(
            "new-file-global",
            labels::GLOBAL.to_string(),
            labels::yours_in(folder),
            NewDefinitionPlace::You,
        );
        let repo = form.repo.as_ref().map(|folder| {
            let name = labels::in_a_repo(&self.name_of(folder, cx));
            if self.is_off_until_you_trust_it(folder) {
                return card_that_is_off("new-file-repo", name, cx);
            }
            place_card(
                "new-file-repo",
                name,
                labels::SHARED_WITH_YOUR_TEAM.to_string(),
                NewDefinitionPlace::Repo {
                    folder: folder.clone(),
                },
            )
        });
        div().flex().gap(px(10.)).child(yours).children(repo)
    }

    fn what_it_starts_with(&self, form: &NewFile, cx: &Context<ArmsPage>) -> Div {
        let palette = cx.palette();
        let line = |text: String| note(text, palette.muted, cx);
        match (&form.original, form.kind) {
            (None, _) => line(labels::STARTS_WITH_AN_EXAMPLE.to_string()),
            (Some(original), DefinitionKind::Arm) => line(labels::starts_as(&original.shown_name)),
            (Some(original), DefinitionKind::Loop) => {
                let picked = dropdown("loop-to-copy", visible(&original.shown_name), cx)
                    .debug_selector(|| "loop-to-copy".to_string());
                let open = cx.listener(|page, _, window, cx| page.open_loops_menu(window, cx));
                let picked = self.opens(&MenuOf::Loops, picked, open, cx);
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(line(labels::COPY_THE_STAGES_OF.to_string()))
                    .child(
                        div()
                            .relative()
                            .child(picked)
                            .children(self.menu_over_the_form(&MenuOf::Loops, Anchor::TopRight)),
                    )
            }
        }
    }
}

fn name_field(form: &NewFile, cx: &Context<ArmsPage>) -> Div {
    let palette = cx.palette();
    let border = match form.trouble {
        Some(_) => palette.error_border,
        None => palette.active,
    };
    let input = Input::new(&form.name).appearance(false);
    div()
        .debug_selector(|| "new-file-name".to_string())
        .on_action(cx.listener(|page, _: &Enter, window, cx| page.create(window, cx)))
        .flex()
        .items_center()
        .h(px(FIELD_HEIGHT))
        .rounded(px(6.))
        .border_1()
        .border_color(hsla(border))
        .bg(hsla(palette.background))
        .text_color(hsla(palette.text))
        .child(input.text_role(TextRole::Mono, cx))
}

fn card(id: &'static str, name: String, line: String, is_picked: bool, cx: &App) -> Stateful<Div> {
    let palette = cx.palette();
    let (fill, border, name_color, line_color) = if is_picked {
        let blue = palette.tako_blue_text;
        (palette.ice, palette.active, blue, blue)
    } else {
        let border = palette.border;
        (palette.background, border, palette.text, palette.muted)
    };
    let name = if is_picked {
        labels::picked(&name)
    } else {
        name
    };
    text_button(div().id(id), name.clone(), cx)
        .debug_selector(move || id.to_string())
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap(px(3.))
        .px(px(11.))
        .py(px(7.))
        .rounded(px(6.))
        .border_1()
        .border_color(hsla(border))
        .bg(hsla(fill))
        .child(
            div()
                .truncate()
                .text_role(TextRole::Label, cx)
                .text_color(hsla(name_color))
                .child(name),
        )
        .child(
            div()
                .truncate()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(line_color))
                .child(line),
        )
}

fn card_that_is_off(id: &'static str, name: String, cx: &App) -> Stateful<Div> {
    let palette = cx.palette();
    div()
        .id(id)
        .debug_selector(move || id.to_string())
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap(px(3.))
        .px(px(11.))
        .py(px(7.))
        .rounded(px(6.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.fill))
        .child(
            div()
                .truncate()
                .text_role(TextRole::Label, cx)
                .text_color(hsla(palette.faint))
                .child(name),
        )
        .child(
            div()
                .truncate()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.label))
                .child(labels::OFF_UNTIL_YOU_TRUST_IT),
        )
}

fn answers(form: &NewFile, cx: &Context<ArmsPage>) -> impl IntoElement {
    let cancel = other_button("cancel-new-file", labels::CANCEL, cx)
        .on_click(cx.listener(|page, _, window, cx| page.close_form(window, cx)));
    let create = if form.can_be_created(cx) {
        main_button("create-new-file", labels::CREATE_AND_OPEN, cx)
            .on_click(cx.listener(|page, _, window, cx| page.create(window, cx)))
    } else {
        gray_button("create-new-file", labels::CREATE_AND_OPEN, cx)
    };
    div()
        .flex()
        .items_center()
        .justify_end()
        .gap_2()
        .child(cancel)
        .child(create)
}
