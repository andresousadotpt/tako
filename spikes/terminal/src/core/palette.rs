use alacritty_terminal::term::color::Colors;
use alacritty_terminal::vte::ansi::{Color, NamedColor};

use crate::screen::Rgb;

const NAMED: [u32; 16] = [
    0x1d1f21, 0xcc6666, 0xb5bd68, 0xf0c674, 0x81a2be, 0xb294bb, 0x8abeb7, 0xc5c8c6, 0x666666,
    0xd54e53, 0xb9ca4a, 0xe7c547, 0x7aa6da, 0xc397d8, 0x70c0b1, 0xeaeaea,
];
const CUBE_LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];

pub fn resolve(color: Color, colors: &Colors) -> Option<Rgb> {
    match color {
        Color::Spec(color) => Some(Rgb {
            red: color.r,
            green: color.g,
            blue: color.b,
        }),
        Color::Indexed(index) => Some(indexed(index, colors)),
        Color::Named(named) => resolve_named(named, colors),
    }
}

fn resolve_named(named: NamedColor, colors: &Colors) -> Option<Rgb> {
    let index = named as usize;
    if let Ok(index) = u8::try_from(index) {
        return Some(indexed(index, colors));
    }
    let base = match named {
        NamedColor::DimBlack => NamedColor::Black,
        NamedColor::DimRed => NamedColor::Red,
        NamedColor::DimGreen => NamedColor::Green,
        NamedColor::DimYellow => NamedColor::Yellow,
        NamedColor::DimBlue => NamedColor::Blue,
        NamedColor::DimMagenta => NamedColor::Magenta,
        NamedColor::DimCyan => NamedColor::Cyan,
        NamedColor::DimWhite => NamedColor::White,
        _ => return changed(index, colors),
    };
    resolve_named(base, colors)
}

fn indexed(index: u8, colors: &Colors) -> Rgb {
    changed(usize::from(index), colors).unwrap_or_else(|| default_color(index))
}

fn changed(index: usize, colors: &Colors) -> Option<Rgb> {
    colors[index].map(|color| Rgb {
        red: color.r,
        green: color.g,
        blue: color.b,
    })
}

fn default_color(index: u8) -> Rgb {
    match index {
        0..16 => {
            let [_, red, green, blue] = NAMED[usize::from(index)].to_be_bytes();
            Rgb { red, green, blue }
        }
        16..232 => {
            let cube = usize::from(index - 16);
            Rgb {
                red: CUBE_LEVELS[cube / 36],
                green: CUBE_LEVELS[cube / 6 % 6],
                blue: CUBE_LEVELS[cube % 6],
            }
        }
        232.. => {
            let level = 8 + 10 * (index - 232);
            Rgb {
                red: level,
                green: level,
                blue: level,
            }
        }
    }
}
