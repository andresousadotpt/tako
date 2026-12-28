use gpui::{App, Hsla, Styled};
use gpui_component::{ActiveTheme, Colorize};

const FADED: f32 = 0.5;

pub fn off_field<Field: Styled>(field: Field, is_off: bool, cx: &App) -> Field {
    if !is_off {
        return field;
    }
    field
        .bg(off_fill(cx).opacity(FADED))
        .border_color(cx.theme().input)
}

pub fn off_fill(cx: &App) -> Hsla {
    let theme = cx.theme();
    theme.input.mix_oklab(theme.transparent, 0.8)
}
