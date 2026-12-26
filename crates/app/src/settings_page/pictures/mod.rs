use gpui::{App, Div, SharedString};
use gpui_component::ThemeMode;

use crate::settings_page::pictures::editor::Example;
use crate::settings_page::pictures::window::Looks;

mod code;
pub mod editor;
pub mod window;

#[derive(Debug, Clone, PartialEq)]
pub enum Picture {
    Window(Looks),
    SyntaxTheme { mode: ThemeMode, name: SharedString },
    Editor(Example),
}

impl Picture {
    pub fn draw(&self, cx: &App) -> Div {
        match self {
            Picture::Window(looks) => window::draw(*looks),
            Picture::SyntaxTheme { mode, name } => code::theme_sample(*mode, name, cx),
            Picture::Editor(example) => editor::draw(*example, cx),
        }
    }
}
