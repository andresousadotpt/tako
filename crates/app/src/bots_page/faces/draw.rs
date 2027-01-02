use gpui::prelude::FluentBuilder;
use gpui::{
    App, Context, Div, InteractiveElement, KeyDownEvent, ParentElement, Stateful,
    StatefulInteractiveElement, Styled, div, px,
};
use tako_protocol::bot::{Bot, Face};

use super::{DRAWN, Faces};
use crate::bots_page::settings::labels::face as name_of;
use crate::bots_page::{BotsPage, labels};
use crate::focus::stays_inside;
use crate::parts::button::{NamedButton, is_a_stop_for_tab};
use crate::parts::face::face;
use crate::parts::menu::menu_box;
use crate::pull_requests::draw::note;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const WIDTH: f32 = 300.;
const CELL: f32 = 60.;
const FACE: f32 = 48.;

impl BotsPage {
    pub(in crate::bots_page) fn faces_popover(
        &self,
        bot: &Bot,
        now: &Face,
        cx: &Context<BotsPage>,
    ) -> Option<Stateful<Div>> {
        let Faces { focus, trouble, .. } = self.faces.as_ref()?;
        let palette = cx.palette();
        let drawn = DRAWN.map(|one| self.face_cell(bot, one, now, cx));
        let upload = round("upload-a-face".to_string(), labels::UPLOAD, cx)
            .flex_col()
            .border_1()
            .border_dashed()
            .border_color(hsla(palette.border_strong))
            .bg(hsla(palette.subtle))
            .text_color(hsla(palette.muted))
            .child("+")
            .child(div().text_role(TextRole::Small, cx).child(labels::UPLOAD))
            .on_click(cx.listener(|page, _, window, cx| page.upload_a_face(window, cx)));
        let initials = self.face_cell(bot, Face::Initials, now, cx);
        let picture =
            matches!(now, Face::Image(_)).then(|| self.face_cell(bot, now.clone(), now, cx));
        let cells = div()
            .flex()
            .flex_wrap()
            .gap(px(8.))
            .children(drawn)
            .child(upload)
            .child(initials)
            .children(picture);
        let title = div()
            .text_role(TextRole::Label, cx)
            .text_color(hsla(palette.text))
            .child(labels::pick_a_face_for(&bot.id));
        let says = match trouble {
            Some(why) => {
                note(*why, palette.error, cx).debug_selector(|| "cant-use-the-picture".to_string())
            }
            None => note(labels::ANY_IMAGE_WORKS, palette.muted, cx),
        };
        let popover = stays_inside(menu_box("faces", WIDTH, cx), focus)
            .track_focus(focus)
            .gap(px(12.))
            .p(px(16.))
            .on_key_down(cx.listener(|page, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    page.close_the_faces(window, cx);
                }
            }))
            .on_mouse_down_out(cx.listener(|page, _, window, cx| page.close_the_faces(window, cx)))
            .child(title)
            .child(cells)
            .child(says);
        Some(popover)
    }

    fn face_cell(&self, bot: &Bot, one: Face, now: &Face, cx: &Context<BotsPage>) -> Stateful<Div> {
        let name = name_of(&one);
        let id = format!("face-{}", name.to_lowercase().replace(' ', "-"));
        let is_on = one == *now;
        let side = match one {
            Face::Initials if !is_on => CELL,
            _ => FACE,
        };
        round(id, name, cx)
            .when(is_on, |cell| {
                cell.border_2()
                    .border_color(hsla(cx.palette().tako_blue_text))
            })
            .child(face(&bot.id, &one, side, cx))
            .on_click(cx.listener(move |page, _, window, cx| {
                if is_on {
                    page.close_the_faces(window, cx);
                } else {
                    page.pick_a_face(one.clone(), window, cx);
                }
            }))
    }
}

fn round(id: String, name: &'static str, cx: &App) -> Stateful<Div> {
    let selector = id.clone();
    let active = hsla(cx.palette().active);
    is_a_stop_for_tab(div().id(id).button_named(name))
        .debug_selector(move || selector)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(CELL))
        .rounded_full()
        .cursor_pointer()
        .focus_visible(move |style| style.border_2().border_color(active))
}
