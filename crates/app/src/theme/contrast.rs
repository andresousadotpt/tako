use crate::theme::palette::{BADGE_HUES, Color, Palette};

pub const AA_TEXT: f32 = 4.5;
pub const DISABLED_TEXT_FLOOR: f32 = 2.0;

pub fn ratio(first: Color, second: Color) -> f32 {
    let first = relative_luminance(first);
    let second = relative_luminance(second);
    let (lighter, darker) = if first > second {
        (first, second)
    } else {
        (second, first)
    };
    (lighter + 0.05) / (darker + 0.05)
}

fn relative_luminance(color: Color) -> f32 {
    0.2126 * linear_channel(color.red())
        + 0.7152 * linear_channel(color.green())
        + 0.0722 * linear_channel(color.blue())
}

fn linear_channel(channel: u8) -> f32 {
    let value = f32::from(channel) / 255.0;
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

type Role = fn(&Palette) -> Color;

pub struct TextPair {
    pub name: &'static str,
    pub text: Role,
    pub on: Role,
}

const fn pair(name: &'static str, text: Role, on: Role) -> TextPair {
    TextPair { name, text, on }
}

pub const TEXT_PAIRS: &[TextPair] = &[
    pair("text on background", |p| p.text, |p| p.background),
    pair("text on sidebar", |p| p.text, |p| p.sidebar),
    pair("text on nav_highlight", |p| p.text, |p| p.nav_highlight),
    pair("text on fill", |p| p.text, |p| p.fill),
    pair("text on raised", |p| p.text, |p| p.raised),
    pair("text on subtle", |p| p.text, |p| p.subtle),
    pair("text on ice", |p| p.text, |p| p.ice),
    pair("text_soft on background", |p| p.text_soft, |p| p.background),
    pair("text_soft on sidebar", |p| p.text_soft, |p| p.sidebar),
    pair("text_soft on fill", |p| p.text_soft, |p| p.fill),
    pair("text_soft on border", |p| p.text_soft, |p| p.border),
    pair("text_soft on subtle", |p| p.text_soft, |p| p.subtle),
    pair("tako_blue_text on fill", |p| p.tako_blue_text, |p| p.fill),
    pair("error on fill", |p| p.error, |p| p.fill),
    pair("success on fill", |p| p.success, |p| p.fill),
    pair("label on background", |p| p.label, |p| p.background),
    pair("label on fill", |p| p.label, |p| p.fill),
    pair("label on nav_highlight", |p| p.label, |p| p.nav_highlight),
    pair("text_soft on ice_strong", |p| p.text_soft, |p| p.ice_strong),
    pair("muted on background", |p| p.muted, |p| p.background),
    pair("muted on sidebar", |p| p.muted, |p| p.sidebar),
    pair("muted on subtle", |p| p.muted, |p| p.subtle),
    pair("muted on raised", |p| p.muted, |p| p.raised),
    pair("error on raised", |p| p.error, |p| p.raised),
    pair("muted on ice", |p| p.muted, |p| p.ice),
    pair("primary_text on primary", |p| p.primary_text, |p| p.primary),
    pair("primary_text on error", |p| p.primary_text, |p| p.error),
    pair(
        "on_tako_blue on tako_blue",
        |p| p.on_tako_blue,
        |p| p.tako_blue,
    ),
    pair(
        "tako_blue_text on background",
        |p| p.tako_blue_text,
        |p| p.background,
    ),
    pair(
        "tako_blue_text on sidebar",
        |p| p.tako_blue_text,
        |p| p.sidebar,
    ),
    pair(
        "tako_blue_text on nav_highlight",
        |p| p.tako_blue_text,
        |p| p.nav_highlight,
    ),
    pair(
        "tako_blue_text on raised",
        |p| p.tako_blue_text,
        |p| p.raised,
    ),
    pair(
        "tako_blue_text on subtle",
        |p| p.tako_blue_text,
        |p| p.subtle,
    ),
    pair("tako_blue_text on ice", |p| p.tako_blue_text, |p| p.ice),
    pair(
        "tako_blue_text on ice_strong",
        |p| p.tako_blue_text,
        |p| p.ice_strong,
    ),
    pair("error on background", |p| p.error, |p| p.background),
    pair("error on sidebar", |p| p.error, |p| p.sidebar),
    pair("error on subtle", |p| p.error, |p| p.subtle),
    pair("error on error_box", |p| p.error, |p| p.error_box),
    pair("soon on background", |p| p.soon, |p| p.background),
    pair("soon on sidebar", |p| p.soon, |p| p.sidebar),
    pair("soon on subtle", |p| p.soon, |p| p.subtle),
    pair("soon on success_box", |p| p.soon, |p| p.success_box),
    pair("soon on error_box", |p| p.soon, |p| p.error_box),
    pair("text on soon_box", |p| p.text, |p| p.soon_box),
    pair("soon on soon_badge", |p| p.soon, |p| p.soon_badge),
    pair("text on soon_badge", |p| p.text, |p| p.soon_badge),
    pair("text_soft on soon_badge", |p| p.text_soft, |p| p.soon_badge),
    pair("success on background", |p| p.success, |p| p.background),
    pair("success on sidebar", |p| p.success, |p| p.sidebar),
    pair("success on raised", |p| p.success, |p| p.raised),
    pair("success on subtle", |p| p.success, |p| p.subtle),
    pair("success on success_box", |p| p.success, |p| p.success_box),
    pair("log_text on log_box", |p| p.log_text, |p| p.log_box),
    pair(
        "log_text on log_selection",
        |p| p.log_text,
        |p| p.log_selection,
    ),
    pair("log_muted on log_box", |p| p.log_muted, |p| p.log_box),
    pair(
        "log_control_text on log_control",
        |p| p.log_control_text,
        |p| p.log_control,
    ),
    pair(
        "log_control_text on log_track",
        |p| p.log_control_text,
        |p| p.log_track,
    ),
    pair("band_text on band", |p| p.band_text, |p| p.band),
    pair(
        "band_text on band_control",
        |p| p.band_text,
        |p| p.band_control,
    ),
    pair("log_muted on band", |p| p.log_muted, |p| p.band),
    pair("band_blue on band", |p| p.band_blue, |p| p.band),
    pair("band_soon on band", |p| p.band_soon, |p| p.band),
    pair(
        "band_success on band_control",
        |p| p.band_success,
        |p| p.band_control,
    ),
];

pub const DISABLED_PAIRS: &[TextPair] = &[
    pair("faint on background", |p| p.faint, |p| p.background),
    pair("faint on sidebar", |p| p.faint, |p| p.sidebar),
    pair("faint on raised", |p| p.faint, |p| p.raised),
    pair("faint on subtle", |p| p.faint, |p| p.subtle),
    pair("faint on border", |p| p.faint, |p| p.border),
];

pub fn terminal_ratios(palette: &Palette) -> [f32; 16] {
    palette
        .terminal_colors()
        .map(|color| ratio(color, palette.background))
}

pub fn badge_ratios(palette: &Palette) -> [f32; BADGE_HUES] {
    palette.badges.map(|badge| ratio(badge.text, badge.fill))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::palette::{DARK, LIGHT};

    const MODES: [(&str, &Palette); 2] = [("light", &LIGHT), ("dark", &DARK)];

    fn assert_close(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 0.01,
            "expected {expected}, got {actual}"
        );
    }

    #[test]
    fn black_on_white_is_21() {
        assert_close(ratio(Color(0x000000), Color(0xFFFFFF)), 21.0);
    }

    #[test]
    fn a_color_on_itself_is_1() {
        assert_close(ratio(Color(0x1C4D8D), Color(0x1C4D8D)), 1.0);
    }

    #[test]
    fn the_order_of_the_colors_does_not_matter() {
        assert_close(
            ratio(Color(0x71717A), Color(0xFFFFFF)),
            ratio(Color(0xFFFFFF), Color(0x71717A)),
        );
    }

    #[test]
    fn known_values_match_the_tdd() {
        assert_close(ratio(Color(0x71717A), Color(0xFFFFFF)), 4.83);
        assert_close(ratio(Color(0x777777), Color(0xFFFFFF)), 4.48);
        assert_close(ratio(Color(0xA1A1AA), Color(0xFFFFFF)), 2.56);
    }

    #[test]
    fn every_text_pair_passes_aa_in_both_modes() {
        for (mode, palette) in MODES {
            for pair in TEXT_PAIRS {
                let value = ratio((pair.text)(palette), (pair.on)(palette));
                assert!(value >= AA_TEXT, "{mode}: {} is {value:.2}", pair.name);
            }
        }
    }

    #[test]
    fn every_badge_passes_aa_in_both_modes() {
        for (mode, palette) in MODES {
            for (hue, value) in badge_ratios(palette).into_iter().enumerate() {
                assert!(value >= AA_TEXT, "{mode}: badge {hue} is {value:.2}");
            }
        }
    }

    #[test]
    fn a_box_of_the_brain_map_is_readable_at_each_level() {
        const LARGE_TEXT: f32 = 3.;
        for (mode, palette) in MODES {
            for (level, (fill, text)) in palette.known.iter().zip(palette.on_known).enumerate() {
                let value = ratio(text, *fill);
                assert!(value >= LARGE_TEXT, "{mode}: level {level} is {value:.2}");
            }
        }
    }

    #[test]
    fn every_terminal_color_but_black_in_dark_passes_aa() {
        for (mode, palette) in MODES {
            for (color, value) in terminal_ratios(palette).into_iter().enumerate() {
                let is_black_in_dark = mode == "dark" && color == 0;
                assert!(
                    value >= AA_TEXT || is_black_in_dark,
                    "{mode}: terminal color {color} is {value:.2}"
                );
            }
        }
    }

    #[test]
    fn disabled_text_stays_above_its_floor() {
        for (mode, palette) in MODES {
            for pair in DISABLED_PAIRS {
                let value = ratio((pair.text)(palette), (pair.on)(palette));
                assert!(
                    value >= DISABLED_TEXT_FLOOR,
                    "{mode}: {} is {value:.2}",
                    pair.name
                );
            }
        }
    }
}
