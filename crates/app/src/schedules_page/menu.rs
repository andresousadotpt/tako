use gpui::{
    Context, Div, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    Stateful, StatefulInteractiveElement, Styled, Window, div, px,
};
use tako_protocol::schedule::{Schedule, ScheduleId};

use super::{SchedulesPage, labels};
use crate::focus::stays_inside;
use crate::labels::OPEN_FILE;
use crate::parts::button::text_button;
use crate::parts::menu::menu_box;
use crate::theme::palette::Color;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const WIDTH: f32 = 210.;

pub(super) struct RowMenu {
    schedule: ScheduleId,
    focus: FocusHandle,
    focus_before: Option<FocusHandle>,
}

impl SchedulesPage {
    pub(super) fn open_the_menu(
        &mut self,
        schedule: ScheduleId,
        window: &mut Window,
        cx: &mut Context<SchedulesPage>,
    ) {
        let focus = cx.focus_handle();
        let focus_before = window.focused(cx);
        focus.focus(window, cx);
        self.menu = Some(RowMenu {
            schedule,
            focus,
            focus_before,
        });
        cx.notify();
    }

    pub(super) fn close_the_menu(&mut self, window: &mut Window, cx: &mut Context<SchedulesPage>) {
        let menu = self.menu.take();
        if let Some(before) = menu.and_then(|menu| menu.focus_before) {
            before.focus(window, cx);
        }
        cx.notify();
    }

    pub(super) fn shows_the_menu_of(&self, schedule: &ScheduleId) -> bool {
        let menu = self.menu.as_ref();
        menu.is_some_and(|menu| menu.schedule == *schedule)
    }

    pub(super) fn menu_of(
        &self,
        schedule: &Schedule,
        cx: &Context<SchedulesPage>,
    ) -> Option<impl IntoElement + use<>> {
        let menu = self.menu.as_ref();
        let menu = menu.filter(|menu| menu.schedule == schedule.id)?;
        let palette = cx.palette();
        let (path, on) = (schedule.path.clone(), schedule.on);
        let (turned, deleted) = (schedule.id.clone(), schedule.id.clone());
        let turn = if on {
            labels::TURN_OFF
        } else {
            labels::TURN_ON
        };
        let rows = [
            row("open-the-schedule", OPEN_FILE, palette.text, cx).on_click(cx.listener(
                move |page, _, window, cx| {
                    page.close_the_menu(window, cx);
                    cx.open_with_system(&path);
                },
            )),
            row("turn-the-schedule", turn, palette.text, cx).on_click(cx.listener(
                move |page, _, window, cx| {
                    page.close_the_menu(window, cx);
                    page.turn(turned.clone(), !on, cx);
                },
            )),
            row("delete-the-schedule", labels::DELETE_IT, palette.error, cx).on_click(cx.listener(
                move |page, _, window, cx| {
                    page.close_the_menu(window, cx);
                    page.ask_to_delete(deleted.clone(), window, cx);
                },
            )),
        ];
        let menu_box = stays_inside(menu_box("schedule-menu", WIDTH, cx), &menu.focus)
            .track_focus(&menu.focus)
            .on_key_down(cx.listener(|page, event: &KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "escape" => page.close_the_menu(window, cx),
                    "down" => window.focus_next(cx),
                    "up" => window.focus_prev(cx),
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .on_mouse_down_out(cx.listener(|page, _, window, cx| page.close_the_menu(window, cx)))
            .children(rows);
        Some(menu_box)
    }
}

fn row(
    id: &'static str,
    label: &'static str,
    color: Color,
    cx: &Context<SchedulesPage>,
) -> Stateful<Div> {
    let hover = hsla(cx.palette().fill);
    text_button(div().id(id), label, cx)
        .debug_selector(move || id.to_string())
        .px_2()
        .py(px(7.))
        .rounded(px(6.))
        .text_role(TextRole::Body, cx)
        .text_color(hsla(color))
        .hover(move |style| style.bg(hover))
        .focus_visible(move |style| style.bg(hover))
        .child(label)
}
