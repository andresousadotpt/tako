use gpui::{App, Div, SharedString};
use gpui_component::ThemeMode;
use tako_crash::CrashReports;

use crate::settings_page::pictures::editor::Example;
use crate::settings_page::pictures::flash_round::Round;
use crate::settings_page::pictures::menu_bar::MenuPicture;
use crate::settings_page::pictures::no_ai_drill::Shelf;
use crate::settings_page::pictures::window::Looks;

pub mod arrow;
mod code;
mod crash;
pub mod editor;
pub mod flash_round;
pub mod flow;
pub mod meaning;
pub mod menu_bar;
pub mod no_ai_drill;
mod place;
pub mod secrets;
pub mod sizes_bar;
pub mod window;

pub const DRAWING_WIDTH: f32 = 532.;

#[derive(Debug, Clone, PartialEq)]
pub enum Picture {
    Window(Looks),
    SyntaxTheme { mode: ThemeMode, name: SharedString },
    Editor(Example),
    FlashRound(Round),
    MenuBar(MenuPicture),
    NoAiDrill(Shelf),
    Crash(CrashReports),
}

impl Picture {
    pub fn draw(&self, cx: &App) -> Div {
        match self {
            Picture::Window(looks) => window::draw(*looks),
            Picture::SyntaxTheme { mode, name } => code::theme_sample(*mode, name, cx),
            Picture::Editor(example) => editor::draw(*example, cx),
            Picture::FlashRound(round) => flash_round::draw(*round, cx),
            Picture::MenuBar(menu) => menu_bar::draw(*menu, cx),
            Picture::NoAiDrill(shelf) => no_ai_drill::draw(*shelf, cx),
            Picture::Crash(setting) => crash::draw(*setting, cx),
        }
    }
}
