pub mod click;
pub mod draw;
pub mod model;
pub mod setting;
pub mod source;

use std::sync::Arc;

use futures::StreamExt;
use futures::channel::mpsc;
use gpui::{App, AppContext, Entity, Global, Subscription};
use tray_icon::TrayIcon;
use tray_icon::menu::MenuEvent;

use self::source::{MenuBar, MenuChanged};
use crate::shell;

struct MenuBarItem {
    _icon: TrayIcon,
    _menu: Entity<MenuBar>,
    _redraws: Subscription,
}

impl Global for MenuBarItem {}

pub fn add(cx: &mut App) -> Result<(), String> {
    let icon = draw::new_icon()?;
    let menu = follow_takod(cx);
    show(&menu, &icon, cx);
    let own = icon.clone();
    let redraws = cx.subscribe(&menu, move |menu, _: &MenuChanged, cx| {
        show(&menu, &own, cx);
    });
    forward_menu_clicks(menu.clone(), cx);
    cx.set_global(MenuBarItem {
        _icon: icon,
        _menu: menu,
        _redraws: redraws,
    });
    Ok(())
}

pub fn follow_takod(cx: &mut App) -> Entity<MenuBar> {
    let connection = shell::connection(cx);
    cx.new(|cx| MenuBar::new(connection, cx))
}

fn show(menu: &Entity<MenuBar>, icon: &TrayIcon, cx: &App) {
    if let Err(error) = draw::draw(menu.read(cx).model(), icon) {
        tracing::warn!(%error, "can't draw the menu of the menu bar item");
    }
}

fn forward_menu_clicks(menu: Entity<MenuBar>, cx: &mut App) {
    let (sender, mut clicks) = mpsc::unbounded();
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        let _ = sender.unbounded_send(event.id.0);
    })));
    cx.spawn(async move |cx| {
        while let Some(id) = clicks.next().await {
            if let Some(command) = click::command_of(&id) {
                cx.update(|cx| click::run(command, &menu, cx));
            }
        }
    })
    .detach();
}
