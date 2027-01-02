use std::io::Cursor;

use tako_platform::menu_text;
use tray_icon::menu::accelerator::Accelerator;
use tray_icon::menu::{Error, Menu, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use super::click::{STOP_ALL_AND_QUIT, id_of};
use super::model::{Dot, Line, MenuModel, Opens, Row};
use crate::labels::menu_bar as labels;
use crate::shortcut::keys::Keys;

const LOGO: &[u8] = include_bytes!("../../../../assets/logo/png/tako-32.png");

pub fn new_icon() -> Result<TrayIcon, String> {
    TrayIconBuilder::new()
        .with_icon(logo_icon()?)
        .with_tooltip("tako")
        .build()
        .map_err(|error| error.to_string())
}

pub fn draw(model: &MenuModel, icon: &TrayIcon) -> Result<(), Error> {
    icon.set_menu(Some(Box::new(menu(&model.rows)?)));
    let dots = menu_text::dots(model.dots.working, model.dots.needs_you);
    icon.set_attributed_title(Some(&dots));
    Ok(())
}

pub fn logo_icon() -> Result<Icon, String> {
    let (rgba, width, height) = decode_png(LOGO)?;
    Icon::from_rgba(rgba, width, height).map_err(|error| error.to_string())
}

fn menu(rows: &[Row]) -> Result<Menu, Error> {
    let menu = Menu::new();
    let texts: Vec<menu_text::Line<'_>> = rows.iter().filter_map(text_of).collect();
    let mut drawn = menu_text::lines(&texts).into_iter();
    for row in rows {
        match row {
            Row::Header(text) => menu.append(&PredefinedMenuItem::section_header(text))?,
            Row::Separator => menu.append(&PredefinedMenuItem::separator())?,
            Row::OpenTako(shortcut) => menu.append(&open_tako(shortcut.as_ref()))?,
            Row::StopAllAndQuit => {
                let text = labels::STOP_ALL_AND_QUIT;
                menu.append(&MenuItem::with_id(STOP_ALL_AND_QUIT, text, true, None))?
            }
            Row::Line(_, line) => {
                let item = MenuItem::with_id(id_of(&line.opens), &line.title, true, None);
                item.set_attributed_title(drawn.next().as_deref());
                menu.append(&item)?
            }
        }
    }
    Ok(menu)
}

fn text_of(row: &Row) -> Option<menu_text::Line<'_>> {
    let Row::Line(dot, Line { title, aside, .. }) = row else {
        return None;
    };
    let dot = dot.map(|dot| match dot {
        Dot::NeedsYou => menu_text::Dot::NeedsYou,
        Dot::Works => menu_text::Dot::Works,
    });
    let aside = aside.as_deref();
    Some(menu_text::Line { dot, title, aside })
}

fn open_tako(shortcut: Option<&Keys>) -> MenuItem {
    let keys = shortcut.map(|keys| Accelerator::new(keys.hotkey.mods, keys.hotkey.key));
    MenuItem::with_id(id_of(&Opens::Tako), labels::OPEN_TAKO, true, keys)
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
    fn the_logo_decodes_to_rgba_pixels() {
        let (rgba, width, height) = decode_png(LOGO).unwrap();
        assert_eq!((width, height), (32, 32));
        assert_eq!(rgba.len(), 32 * 32 * 4);
    }
}
