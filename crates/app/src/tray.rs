use std::io::Cursor;
use std::sync::Arc;

use futures::StreamExt;
use futures::channel::mpsc;
use gpui::{App, Global};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use crate::shell;

const LOGO: &[u8] = include_bytes!("../../../assets/logo/png/tako-32.png");
const OPEN_TAKO: &str = "open-tako";
const STOP_ALL_AND_QUIT: &str = "stop-all-and-quit";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuCommand {
    OpenTako,
    StopAllAndQuit,
}

struct MenuBarItem {
    _icon: TrayIcon,
}

impl Global for MenuBarItem {}

pub fn add(cx: &mut App) -> Result<(), String> {
    let icon = TrayIconBuilder::new()
        .with_icon(logo_icon()?)
        .with_tooltip("tako")
        .with_menu(Box::new(menu()?))
        .build()
        .map_err(|error| error.to_string())?;
    forward_menu_clicks(cx);
    cx.set_global(MenuBarItem { _icon: icon });
    Ok(())
}

pub fn menu_command(id: &str) -> Option<MenuCommand> {
    match id {
        OPEN_TAKO => Some(MenuCommand::OpenTako),
        STOP_ALL_AND_QUIT => Some(MenuCommand::StopAllAndQuit),
        _ => None,
    }
}

pub fn logo_icon() -> Result<Icon, String> {
    let (rgba, width, height) = decode_png(LOGO)?;
    Icon::from_rgba(rgba, width, height).map_err(|error| error.to_string())
}

fn menu() -> Result<Menu, String> {
    let menu = Menu::new();
    menu.append_items(&[
        &MenuItem::with_id(OPEN_TAKO, "Open tako", true, None),
        &PredefinedMenuItem::separator(),
        &MenuItem::with_id(STOP_ALL_AND_QUIT, "Stop all and quit", true, None),
    ])
    .map_err(|error| error.to_string())?;
    Ok(menu)
}

fn forward_menu_clicks(cx: &mut App) {
    let (sender, mut clicks) = mpsc::unbounded();
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        let _ = sender.unbounded_send(event.id.0);
    })));
    cx.spawn(async move |cx| {
        while let Some(id) = clicks.next().await {
            if let Some(command) = menu_command(&id) {
                cx.update(|cx| run(command, cx));
            }
        }
    })
    .detach();
}

fn run(command: MenuCommand, cx: &mut App) {
    match command {
        MenuCommand::OpenTako => shell::show_window(cx),
        MenuCommand::StopAllAndQuit => shell::stop_all_and_quit(cx),
    }
}

fn decode_png(bytes: &[u8]) -> Result<(Vec<u8>, u32, u32), String> {
    let decoder = png::Decoder::new(Cursor::new(bytes));
    let mut reader = decoder.read_info().map_err(|error| error.to_string())?;
    let size = reader.output_buffer_size().ok_or("the logo is too large")?;
    let mut rgba = vec![0; size];
    let frame = reader
        .next_frame(&mut rgba)
        .map_err(|error| error.to_string())?;
    rgba.truncate(frame.buffer_size());
    Ok((rgba, frame.width, frame.height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_menu_item_runs_one_command() {
        assert_eq!(menu_command(OPEN_TAKO), Some(MenuCommand::OpenTako));
        assert_eq!(
            menu_command(STOP_ALL_AND_QUIT),
            Some(MenuCommand::StopAllAndQuit)
        );
        assert_eq!(menu_command("other"), None);
    }

    #[test]
    fn the_logo_decodes_to_rgba_pixels() {
        let (rgba, width, height) = decode_png(LOGO).unwrap();
        assert_eq!((width, height), (32, 32));
        assert_eq!(rgba.len(), 32 * 32 * 4);
    }
}
