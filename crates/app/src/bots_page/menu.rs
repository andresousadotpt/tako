use gpui::{
    Anchor, Context, Div, FocusHandle, InteractiveElement, KeyDownEvent, ParentElement, Stateful,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use tako_protocol::bot::{Bot, BotContent};

use super::{BotsPage, labels};
use crate::focus::stays_inside;
use crate::labels::OPEN_FILE;
use crate::parts::button::text_button;
use crate::parts::menu::{menu_box, opens_a_menu, under_the_control};
use crate::theme::palette::Color;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const WIDTH: f32 = 210.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum WhichMenu {
    Tabs,
    More,
}

pub(super) struct BotMenu {
    which: WhichMenu,
    focus: FocusHandle,
    focus_before: Option<FocusHandle>,
}

impl BotsPage {
    pub(super) fn open_menu(
        &mut self,
        which: WhichMenu,
        window: &mut Window,
        cx: &mut Context<BotsPage>,
    ) {
        let focus = cx.focus_handle();
        let focus_before = window.focused(cx);
        focus.focus(window, cx);
        self.menu = Some(BotMenu {
            which,
            focus,
            focus_before,
        });
        cx.notify();
    }

    pub(super) fn close_the_menu(&mut self, window: &mut Window, cx: &mut Context<BotsPage>) {
        let menu = self.menu.take();
        if let Some(before) = menu.and_then(|menu| menu.focus_before) {
            before.focus(window, cx);
        }
        cx.notify();
    }

    pub(super) fn open_menu_of(&self, which: WhichMenu) -> Option<&BotMenu> {
        self.menu.as_ref().filter(|menu| menu.which == which)
    }

    pub(super) fn more_button(&self, bot: &Bot, cx: &Context<BotsPage>) -> Div {
        let button = text_button(div().id("bot-more"), labels::MORE_ABOUT_IT, cx)
            .debug_selector(|| "bot-more".to_string())
            .text_role(TextRole::Button, cx)
            .text_color(hsla(cx.palette().muted))
            .child(labels::MORE);
        let open = cx.listener(|page, _, window, cx| page.open_menu(WhichMenu::More, window, cx));
        let close = cx.listener(|page, _, window, cx| page.close_the_menu(window, cx));
        let menu = self.open_menu_of(WhichMenu::More);
        let menu = menu.map(|menu| self.more_menu(menu, bot, cx));
        div()
            .relative()
            .flex_none()
            .child(opens_a_menu(button, menu.is_some(), open, close))
            .children(menu.map(|menu| under_the_control(menu, Anchor::TopRight)))
    }

    fn more_menu(&self, menu: &BotMenu, bot: &Bot, cx: &Context<BotsPage>) -> Stateful<Div> {
        let color = cx.palette().text;
        let (path, on, id) = (bot.path.clone(), bot.on, bot.id.clone());
        let open = self
            .menu_row("open-the-bot", OPEN_FILE, color, cx)
            .on_click(cx.listener(move |page, _, window, cx| {
                page.close_the_menu(window, cx);
                cx.open_with_system(&path);
            }));
        let turn = if on {
            labels::TURN_OFF
        } else {
            labels::TURN_ON
        };
        let turn = self
            .menu_row("turn-the-bot", turn, color, cx)
            .on_click(cx.listener(move |page, _, window, cx| {
                page.close_the_menu(window, cx);
                page.turn(id.clone(), !on, cx);
            }));
        let faces = self
            .menu_row("pick-its-face", labels::PICK_A_FACE, color, cx)
            .on_click(cx.listener(|page, _, window, cx| {
                page.close_the_menu(window, cx);
                page.open_the_faces(window, cx);
            }));
        let id = bot.id.clone();
        let delete = self
            .menu_row("delete-the-bot", labels::DELETE_IT, cx.palette().error, cx)
            .on_click(cx.listener(move |page, _, window, cx| {
                page.close_the_menu(window, cx);
                page.ask_to_delete(id.clone(), window, cx);
            }));
        let is_read = matches!(bot.content, BotContent::Fields(_));
        let rows = [
            Some(open),
            is_read.then_some(faces),
            is_read.then_some(turn),
            Some(delete),
        ];
        self.menu_with(menu, rows.into_iter().flatten(), cx)
    }

    pub(super) fn menu_with(
        &self,
        menu: &BotMenu,
        rows: impl IntoIterator<Item = Stateful<Div>>,
        cx: &Context<BotsPage>,
    ) -> Stateful<Div> {
        stays_inside(menu_box("bot-menu", WIDTH, cx), &menu.focus)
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
            .children(rows)
    }

    pub(super) fn menu_row(
        &self,
        id: &'static str,
        label: &'static str,
        color: Color,
        cx: &Context<BotsPage>,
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
}
