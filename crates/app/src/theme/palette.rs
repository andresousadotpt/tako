#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color(pub u32);

impl Color {
    pub const fn red(self) -> u8 {
        (self.0 >> 16) as u8
    }

    pub const fn green(self) -> u8 {
        (self.0 >> 8) as u8
    }

    pub const fn blue(self) -> u8 {
        self.0 as u8
    }

    pub fn mix(self, other: Color, amount: f32) -> Color {
        let channel = |own: u8, theirs: u8| {
            let mixed = f32::from(own) + (f32::from(theirs) - f32::from(own)) * amount;
            u32::from(mixed.round() as u8)
        };
        Color(
            channel(self.red(), other.red()) << 16
                | channel(self.green(), other.green()) << 8
                | channel(self.blue(), other.blue()),
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BadgeColors {
    pub fill: Color,
    pub text: Color,
}

pub const BADGE_HUES: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub background: Color,
    pub sidebar: Color,
    pub subtle: Color,
    pub raised: Color,
    pub fill: Color,
    pub nav_highlight: Color,
    pub border: Color,
    pub border_strong: Color,
    pub text: Color,
    pub text_soft: Color,
    pub label: Color,
    pub muted: Color,
    pub faint: Color,
    pub primary: Color,
    pub primary_text: Color,
    pub tako_blue: Color,
    pub on_tako_blue: Color,
    pub tako_blue_text: Color,
    pub active: Color,
    pub ice: Color,
    pub ice_strong: Color,
    pub error: Color,
    pub error_box: Color,
    pub error_border: Color,
    pub removed_word: Color,
    pub soon: Color,
    pub soon_badge: Color,
    pub soon_box: Color,
    pub soon_border: Color,
    pub success: Color,
    pub success_box: Color,
    pub success_border: Color,
    pub added_word: Color,
    pub log_box: Color,
    pub log_text: Color,
    pub log_selection: Color,
    pub log_muted: Color,
    pub log_control: Color,
    pub log_control_border: Color,
    pub log_control_text: Color,
    pub log_track: Color,
    pub band: Color,
    pub band_text: Color,
    pub band_control: Color,
    pub band_blue: Color,
    pub band_soon: Color,
    pub band_success: Color,
    pub terminal_black: Color,
    pub terminal_red: Color,
    pub terminal_green: Color,
    pub terminal_yellow: Color,
    pub terminal_blue: Color,
    pub terminal_magenta: Color,
    pub terminal_cyan: Color,
    pub terminal_white: Color,
    pub terminal_bright_black: Color,
    pub terminal_bright_red: Color,
    pub terminal_bright_green: Color,
    pub terminal_bright_yellow: Color,
    pub terminal_bright_blue: Color,
    pub terminal_bright_magenta: Color,
    pub terminal_bright_cyan: Color,
    pub terminal_bright_white: Color,
    pub dim: Color,
    pub dim_alpha: f32,
    pub shadow_alpha: f32,
    pub sizes: [Color; 5],
    pub known: [Color; 4],
    pub on_known: [Color; 4],
    pub badges: [BadgeColors; BADGE_HUES],
    pub badge_wash: f32,
}

const fn badge(fill: u32, text: u32) -> BadgeColors {
    BadgeColors {
        fill: Color(fill),
        text: Color(text),
    }
}

pub const LIGHT: Palette = Palette {
    background: Color(0xFFFFFF),
    sidebar: Color(0xF7F7F8),
    subtle: Color(0xFAFAFA),
    raised: Color(0xFFFFFF),
    fill: Color(0xF4F4F5),
    nav_highlight: Color(0xE9E9EC),
    border: Color(0xE4E4E7),
    border_strong: Color(0xD4D4D8),
    text: Color(0x18181B),
    text_soft: Color(0x3F3F46),
    label: Color(0x52525B),
    muted: Color(0x71717A),
    faint: Color(0xA1A1AA),
    primary: Color(0x18181B),
    primary_text: Color(0xFFFFFF),
    tako_blue: Color(0x1C4D8D),
    on_tako_blue: Color(0xFFFFFF),
    tako_blue_text: Color(0x1C4D8D),
    active: Color(0x4988C4),
    ice: Color(0xF3F9FC),
    ice_strong: Color(0xBDE8F5),
    error: Color(0xB91C1C),
    error_box: Color(0xFEF2F2),
    error_border: Color(0xFECACA),
    removed_word: Color(0xFBD3D3),
    soon: Color(0xB45309),
    soon_badge: Color(0xFEF3C7),
    soon_box: Color(0xFFFBEB),
    soon_border: Color(0xF59E0B),
    success: Color(0x15803D),
    success_box: Color(0xF0FDF4),
    success_border: Color(0xBBF7D0),
    added_word: Color(0xCFF3DA),
    log_box: Color(0x18181B),
    log_text: Color(0xE4E4E7),
    log_selection: Color(0x1F3D57),
    log_muted: Color(0xA1A1AA),
    log_control: Color(0x27272A),
    log_control_border: Color(0x52525B),
    log_control_text: Color(0xF4F4F5),
    log_track: Color(0x3F3F46),
    band: Color(0x18181B),
    band_text: Color(0xFFFFFF),
    band_control: Color(0x2E2E33),
    band_blue: Color(0x8DB8EE),
    band_soon: Color(0xFBBF24),
    band_success: Color(0x4ADE80),
    terminal_black: Color(0x18181B),
    terminal_red: Color(0xB91C1C),
    terminal_green: Color(0x15803D),
    terminal_yellow: Color(0xA16207),
    terminal_blue: Color(0x1C4D8D),
    terminal_magenta: Color(0xA21CAF),
    terminal_cyan: Color(0x0E7490),
    terminal_white: Color(0x52525B),
    terminal_bright_black: Color(0x71717A),
    terminal_bright_red: Color(0xDC2626),
    terminal_bright_green: Color(0x047857),
    terminal_bright_yellow: Color(0xB45309),
    terminal_bright_blue: Color(0x2563EB),
    terminal_bright_magenta: Color(0xC026D3),
    terminal_bright_cyan: Color(0x0F766E),
    terminal_bright_white: Color(0x3F3F46),
    dim: Color(0x18181B),
    dim_alpha: 0.25,
    shadow_alpha: 0.12,
    sizes: [
        Color(0x1C4D8D),
        Color(0x0D9488),
        Color(0xB45309),
        Color(0x7C3AED),
        Color(0xA1A1AA),
    ],
    known: [
        Color(0xBDE8F5),
        Color(0x4988C4),
        Color(0x1C4D8D),
        Color(0x0F2854),
    ],
    on_known: [
        Color(0x1C4D8D),
        Color(0xFFFFFF),
        Color(0xFFFFFF),
        Color(0xFFFFFF),
    ],
    badges: [
        badge(0xEDE9FE, 0x6D28D9),
        badge(0xCCFBF1, 0x0F766E),
        badge(0xFFEDD5, 0xC2410C),
        badge(0xE4E4E7, 0x52525B),
        badge(0xE0F2FE, 0x0369A1),
        badge(0xFFE4E6, 0xBE123C),
        badge(0xECFCCB, 0x4D7C0F),
        badge(0xFAE8FF, 0xA21CAF),
    ],
    badge_wash: 0.5,
};

pub const DARK: Palette = Palette {
    background: Color(0x18181B),
    sidebar: Color(0x111113),
    subtle: Color(0x1E1E22),
    raised: Color(0x1F1F23),
    fill: Color(0x27272A),
    nav_highlight: Color(0x2C2C31),
    border: Color(0x2E2E33),
    border_strong: Color(0x3F3F46),
    text: Color(0xF4F4F5),
    text_soft: Color(0xD4D4D8),
    label: Color(0xB4B4BB),
    muted: Color(0xA1A1AA),
    faint: Color(0x71717A),
    primary: Color(0xF4F4F5),
    primary_text: Color(0x18181B),
    tako_blue: Color(0x2F64B0),
    on_tako_blue: Color(0xFFFFFF),
    tako_blue_text: Color(0x8DB8EE),
    active: Color(0x6A9FDA),
    ice: Color(0x15202B),
    ice_strong: Color(0x1F3D57),
    error: Color(0xF87171),
    error_box: Color(0x2A1416),
    error_border: Color(0x5F2124),
    removed_word: Color(0x472123),
    soon: Color(0xFBBF24),
    soon_badge: Color(0x3A2A0C),
    soon_box: Color(0x2A2010),
    soon_border: Color(0xB7791F),
    success: Color(0x4ADE80),
    success_box: Color(0x0F2A1A),
    success_border: Color(0x22543A),
    added_word: Color(0x153C24),
    log_box: Color(0x111113),
    log_text: Color(0xE4E4E7),
    log_selection: Color(0x1F3D57),
    log_muted: Color(0xA1A1AA),
    log_control: Color(0x27272A),
    log_control_border: Color(0x52525B),
    log_control_text: Color(0xF4F4F5),
    log_track: Color(0x3F3F46),
    band: Color(0x09090B),
    band_text: Color(0xF4F4F5),
    band_control: Color(0x2E2E33),
    band_blue: Color(0x8DB8EE),
    band_soon: Color(0xFBBF24),
    band_success: Color(0x4ADE80),
    terminal_black: Color(0x52525B),
    terminal_red: Color(0xF87171),
    terminal_green: Color(0x4ADE80),
    terminal_yellow: Color(0xFBBF24),
    terminal_blue: Color(0x8DB8EE),
    terminal_magenta: Color(0xF0ABFC),
    terminal_cyan: Color(0x67E8F9),
    terminal_white: Color(0xD4D4D8),
    terminal_bright_black: Color(0xA1A1AA),
    terminal_bright_red: Color(0xFCA5A5),
    terminal_bright_green: Color(0x86EFAC),
    terminal_bright_yellow: Color(0xFCD34D),
    terminal_bright_blue: Color(0xBFDBFE),
    terminal_bright_magenta: Color(0xF5D0FE),
    terminal_bright_cyan: Color(0xA5F3FC),
    terminal_bright_white: Color(0xF4F4F5),
    dim: Color(0x000000),
    dim_alpha: 0.50,
    shadow_alpha: 0.40,
    sizes: [
        Color(0x5B8FD6),
        Color(0x2DD4BF),
        Color(0xFBBF24),
        Color(0xA78BFA),
        Color(0x71717A),
    ],
    known: [
        Color(0x1F3D57),
        Color(0x2F64B0),
        Color(0x4988C4),
        Color(0x8DB8EE),
    ],
    on_known: [
        Color(0xBFD8F5),
        Color(0xBFD8F5),
        Color(0x0C1624),
        Color(0x0C1624),
    ],
    badges: [
        badge(0x2E1065, 0xC4B5FD),
        badge(0x042F2E, 0x5EEAD4),
        badge(0x431407, 0xFDBA74),
        badge(0x3F3F46, 0xE4E4E7),
        badge(0x082F49, 0x7DD3FC),
        badge(0x4C0519, 0xFDA4AF),
        badge(0x1A2E05, 0xBEF264),
        badge(0x4A044E, 0xF0ABFC),
    ],
    badge_wash: 0.75,
};

impl Palette {
    pub fn washed(&self, badge: BadgeColors) -> Color {
        badge.fill.mix(self.background, self.badge_wash)
    }

    pub fn terminal_colors(&self) -> [Color; 16] {
        [
            self.terminal_black,
            self.terminal_red,
            self.terminal_green,
            self.terminal_yellow,
            self.terminal_blue,
            self.terminal_magenta,
            self.terminal_cyan,
            self.terminal_white,
            self.terminal_bright_black,
            self.terminal_bright_red,
            self.terminal_bright_green,
            self.terminal_bright_yellow,
            self.terminal_bright_blue,
            self.terminal_bright_magenta,
            self.terminal_bright_cyan,
            self.terminal_bright_white,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixing_moves_each_channel_toward_the_other_color() {
        assert_eq!(Color(0x000000).mix(Color(0xFFFFFF), 0.5), Color(0x808080));
        assert_eq!(Color(0x102030).mix(Color(0x102030), 0.7), Color(0x102030));
        assert_eq!(Color(0xFF0000).mix(Color(0x0000FF), 0.0), Color(0xFF0000));
    }
}
