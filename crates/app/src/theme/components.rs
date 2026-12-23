use std::rc::Rc;

use gpui::SharedString;
use gpui_component::highlighter::HighlightThemeStyle;
use gpui_component::{ThemeConfig, ThemeConfigColors, ThemeMode};

use crate::theme::fonts::Fonts;
use crate::theme::hsla;
use crate::theme::palette::{Color, DARK, LIGHT, Palette};
use crate::theme::syntax::SyntaxThemes;

const FONT_SIZE: f32 = 16.0;
const MONO_FONT_SIZE: f32 = 12.0;
const RADIUS: usize = 6;
const RADIUS_LG: usize = 10;
const HOVER_MIX: f32 = 0.12;
const ACTIVE_MIX: f32 = 0.2;

pub fn config(mode: ThemeMode, fonts: &Fonts, syntax: &SyntaxThemes) -> Rc<ThemeConfig> {
    let (name, palette) = match mode {
        ThemeMode::Light => ("tako light", &LIGHT),
        ThemeMode::Dark => ("tako dark", &DARK),
    };
    let mut config = ThemeConfig::default();
    config.name = name.into();
    config.mode = mode;
    config.font_family = Some(fonts.ui.clone());
    config.mono_font_family = Some(fonts.mono.clone());
    config.font_size = Some(FONT_SIZE);
    config.mono_font_size = Some(MONO_FONT_SIZE);
    config.radius = Some(RADIUS);
    config.radius_lg = Some(RADIUS_LG);
    config.shadow = Some(false);
    config.colors = colors(palette);
    config.highlight = Some(on_the_window(syntax.style(mode), palette));
    Rc::new(config)
}

fn on_the_window(mut style: HighlightThemeStyle, palette: &Palette) -> HighlightThemeStyle {
    style.editor_background = Some(hsla(palette.background));
    style.editor_active_line = Some(hsla(palette.ice));
    style
}

const TRANSPARENT: &str = "#00000000";

fn hex(color: Color) -> Option<SharedString> {
    Some(format!("#{:06X}", color.0).into())
}

fn hover(color: Color, palette: &Palette) -> Option<SharedString> {
    hex(color.mix(palette.text, HOVER_MIX))
}

fn pressed(color: Color, palette: &Palette) -> Option<SharedString> {
    hex(color.mix(palette.text, ACTIVE_MIX))
}

fn colors(p: &Palette) -> ThemeConfigColors {
    let mut c = ThemeConfigColors::default();
    surfaces(&mut c, p);
    buttons(&mut c, p);
    lists_and_tables(&mut c, p);
    status(&mut c, p);
    c
}

fn surfaces(c: &mut ThemeConfigColors, p: &Palette) {
    c.background = hex(p.background);
    c.foreground = hex(p.text);
    c.popover = hex(p.raised);
    c.popover_foreground = hex(p.text);
    c.muted = hex(p.fill);
    c.muted_foreground = hex(p.muted);
    c.border = hex(p.border);
    c.input = hex(p.border_strong);
    c.ring = hex(p.active);
    c.selection = hex(p.ice_strong);
    c.caret = hex(p.text);
    c.accent = hex(p.fill);
    c.accent_foreground = hex(p.text);
    c.link = hex(p.tako_blue_text);
    c.link_hover = hex(p.tako_blue_text);
    c.link_active = hex(p.tako_blue_text);
    c.progress_bar = hex(p.tako_blue);
    c.switch = hex(p.border_strong);
    c.switch_thumb = hex(Color(0xFFFFFF));
    c.slider_bar = hex(p.tako_blue);
    c.slider_thumb = hex(Color(0xFFFFFF));
    c.sidebar = hex(p.sidebar);
    c.sidebar_accent = hex(p.nav_highlight);
    c.sidebar_accent_foreground = hex(p.text);
    c.sidebar_border = hex(p.border);
    c.sidebar_foreground = hex(p.text_soft);
    c.sidebar_primary = hex(p.primary);
    c.sidebar_primary_foreground = hex(p.primary_text);
    c.title_bar = hex(p.sidebar);
    c.title_bar_border = hex(p.border);
    c.status_bar = hex(p.sidebar);
    c.status_bar_border = hex(p.border);
    c.window_border = hex(p.border);
    c.scrollbar = Some(TRANSPARENT.into());
    c.scrollbar_thumb = hex(p.border_strong);
    c.scrollbar_thumb_hover = hex(p.faint);
    c.skeleton = hex(p.fill);
    c.overlay = Some(format!("#000000{:02X}", (p.shadow_alpha * 255.0) as u8).into());
    c.drag_border = hex(p.active);
    c.drop_target = hex(p.ice);
    c.accordion = hex(p.background);
    c.group_box = hex(p.subtle);
    c.group_box_foreground = hex(p.text);
    c.group_box_title_foreground = hex(p.muted);
    c.description_list_label = hex(p.subtle);
    c.description_list_label_foreground = hex(p.label);
    c.tab = hex(p.background);
    c.tab_active = hex(p.background);
    c.tab_active_foreground = hex(p.text);
    c.tab_bar = hex(p.subtle);
    c.tab_bar_segmented = hex(p.fill);
    c.tab_foreground = hex(p.muted);
}

fn buttons(c: &mut ThemeConfigColors, p: &Palette) {
    c.primary = hex(p.primary);
    c.primary_hover = hover(p.primary, p);
    c.primary_active = pressed(p.primary, p);
    c.primary_foreground = hex(p.primary_text);
    c.button_primary = hex(p.primary);
    c.button_primary_hover = hover(p.primary, p);
    c.button_primary_active = pressed(p.primary, p);
    c.button_primary_foreground = hex(p.primary_text);
    c.secondary = hex(p.fill);
    c.secondary_hover = hover(p.fill, p);
    c.secondary_active = pressed(p.fill, p);
    c.secondary_foreground = hex(p.text_soft);
    c.button = hex(p.background);
    c.button_hover = hex(p.fill);
    c.button_active = hex(p.nav_highlight);
    c.button_foreground = hex(p.text_soft);
    c.button_secondary = hex(p.background);
    c.button_secondary_hover = hex(p.fill);
    c.button_secondary_active = hex(p.nav_highlight);
    c.button_secondary_foreground = hex(p.text_soft);
    c.button_info = hex(p.tako_blue);
    c.button_info_hover = hover(p.tako_blue, p);
    c.button_info_active = pressed(p.tako_blue, p);
    c.button_info_foreground = hex(p.on_tako_blue);
    c.button_danger = hex(p.error);
    c.button_danger_hover = hover(p.error, p);
    c.button_danger_active = pressed(p.error, p);
    c.button_danger_foreground = hex(p.background);
    c.button_success = hex(p.success);
    c.button_success_hover = hover(p.success, p);
    c.button_success_active = pressed(p.success, p);
    c.button_success_foreground = hex(p.background);
    c.button_warning = hex(p.soon);
    c.button_warning_hover = hover(p.soon, p);
    c.button_warning_active = pressed(p.soon, p);
    c.button_warning_foreground = hex(p.background);
}

fn lists_and_tables(c: &mut ThemeConfigColors, p: &Palette) {
    c.list = hex(p.background);
    c.list_even = hex(p.background);
    c.list_head = hex(p.subtle);
    c.list_hover = hex(p.fill);
    c.list_active = hex(p.fill);
    c.list_active_border = hex(p.active);
    c.list_highlight_foreground = hex(p.tako_blue_text);
    c.table = hex(p.background);
    c.table_even = hex(p.subtle);
    c.table_head = hex(p.subtle);
    c.table_head_foreground = hex(p.label);
    c.table_foot = hex(p.subtle);
    c.table_foot_foreground = hex(p.label);
    c.table_hover = hex(p.fill);
    c.table_active = hex(p.fill);
    c.table_active_border = hex(p.active);
    c.table_row_border = hex(p.border);
    c.chart_grid = hex(p.border);
    c.chart_1 = hex(p.tako_blue_text);
    c.chart_2 = hex(p.badges[1].text);
    c.chart_3 = hex(p.badges[2].text);
    c.chart_4 = hex(p.badges[0].text);
    c.chart_5 = hex(p.badges[5].text);
    c.chart_bullish = hex(p.success);
    c.chart_bearish = hex(p.error);
}

fn status(c: &mut ThemeConfigColors, p: &Palette) {
    c.info = hex(p.tako_blue_text);
    c.info_hover = hover(p.tako_blue_text, p);
    c.info_active = pressed(p.tako_blue_text, p);
    c.info_foreground = hex(p.on_tako_blue);
    c.danger = hex(p.error);
    c.danger_hover = hover(p.error, p);
    c.danger_active = pressed(p.error, p);
    c.danger_foreground = hex(p.background);
    c.warning = hex(p.soon);
    c.warning_hover = hover(p.soon, p);
    c.warning_active = pressed(p.soon, p);
    c.warning_foreground = hex(p.background);
    c.success = hex(p.success);
    c.success_hover = hover(p.success, p);
    c.success_active = pressed(p.success, p);
    c.success_foreground = hex(p.background);
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;

    const PRIVATE_IN_GPUI_COMPONENT: [&str; 12] = [
        "base.blue",
        "base.blue.light",
        "base.cyan",
        "base.cyan.light",
        "base.green",
        "base.green.light",
        "base.magenta",
        "base.magenta.light",
        "base.red",
        "base.red.light",
        "base.yellow",
        "base.yellow.light",
    ];

    fn unset_colors(config: &ThemeConfig) -> Vec<String> {
        let Value::Object(colors) = serde_json::to_value(&config.colors).unwrap() else {
            panic!("colors are not an object");
        };
        colors
            .into_iter()
            .filter(|(name, value)| {
                value.is_null() && !PRIVATE_IN_GPUI_COMPONENT.contains(&name.as_str())
            })
            .map(|(name, _)| name)
            .collect()
    }

    #[test]
    fn a_scroll_bar_floats_over_the_content() {
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let config = config(mode, &Fonts::default(), &SyntaxThemes::default());
            assert_eq!(config.colors.scrollbar.as_deref(), Some(TRANSPARENT));
        }
    }

    #[test]
    fn every_color_is_set_in_both_modes() {
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let config = config(mode, &Fonts::default(), &SyntaxThemes::default());
            assert_eq!(unset_colors(&config), Vec::<String>::new(), "{mode:?}");
        }
    }

    #[test]
    fn the_config_uses_the_chosen_fonts() {
        let fonts = Fonts {
            ui: "Helvetica".into(),
            mono: "Menlo".into(),
        };
        let config = config(ThemeMode::Dark, &fonts, &SyntaxThemes::default());
        assert_eq!(config.font_family.as_deref(), Some("Helvetica"));
        assert_eq!(config.mono_font_family.as_deref(), Some("Menlo"));
    }

    #[test]
    fn colors_are_written_as_hex() {
        assert_eq!(hex(Color(0x1C4D8D)).as_deref(), Some("#1C4D8D"));
    }
}
