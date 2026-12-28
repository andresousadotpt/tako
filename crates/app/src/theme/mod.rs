pub mod components;
#[cfg(test)]
mod contrast;
pub mod fonts;
pub mod off_field;
pub mod palette;
pub mod syntax;
pub mod type_scale;

use gpui::{App, Hsla, rgb};
use gpui_component::{ActiveTheme, Theme, ThemeMode};
use tako_protocol::terminal::{Rgb, TerminalColors};

use crate::theme::fonts::Fonts;
use crate::theme::palette::{Color, DARK, LIGHT, Palette};
use crate::theme::syntax::SyntaxThemes;

pub fn init(cx: &mut App) {
    fonts::load_bundled(cx);
    syntax::register_takos_queries();
    cx.set_global(Fonts::default());
}

pub fn apply(mode: ThemeMode, cx: &mut App) {
    let fonts = chosen_fonts(cx);
    let syntax = syntax::chosen(cx).clone();
    Theme::update(cx, |theme| {
        theme.light_theme = components::config(ThemeMode::Light, &fonts, &syntax);
        theme.dark_theme = components::config(ThemeMode::Dark, &fonts, &syntax);
    });
    Theme::change(mode, None, cx);
    let letters_you_typed = hsla(cx.palette().tako_blue_text);
    Theme::update(cx, |theme| theme.blue = letters_you_typed);
}

pub fn choose_fonts(fonts: Fonts, cx: &mut App) {
    let fonts = fonts.keep_installed(&fonts::installed(cx));
    if cx.try_global::<Fonts>() == Some(&fonts) {
        return;
    }
    cx.set_global(fonts);
    let mode = cx.theme().mode;
    apply(mode, cx);
}

pub fn choose_syntax_themes(themes: SyntaxThemes, cx: &mut App) {
    if *syntax::chosen(cx) == themes {
        return;
    }
    cx.set_global(themes);
    let mode = cx.theme().mode;
    apply(mode, cx);
}

pub fn chosen_fonts(cx: &App) -> Fonts {
    cx.try_global::<Fonts>().cloned().unwrap_or_default()
}

pub trait TakoTheme {
    fn palette(&self) -> &'static Palette;
}

impl TakoTheme for App {
    fn palette(&self) -> &'static Palette {
        if self.theme().is_dark() {
            &DARK
        } else {
            &LIGHT
        }
    }
}

pub fn terminal_colors(cx: &App) -> TerminalColors {
    terminal_colors_of(cx.palette(), cx.theme().is_dark())
}

pub fn terminal_colors_of(palette: &Palette, dark: bool) -> TerminalColors {
    TerminalColors {
        text: to_rgb(palette.text),
        background: to_rgb(palette.background),
        cursor: to_rgb(palette.text),
        colors: palette.terminal_colors().map(to_rgb),
        dark,
    }
}

fn to_rgb(color: Color) -> Rgb {
    Rgb {
        red: color.red(),
        green: color.green(),
        blue: color.blue(),
    }
}

pub fn hsla(color: Color) -> Hsla {
    rgb(color.0).into()
}
