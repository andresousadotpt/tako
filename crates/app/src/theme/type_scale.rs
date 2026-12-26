use gpui::{App, Font, FontWeight, SharedString, Styled, font, px};
use gpui_component::ActiveTheme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextRole {
    Title,
    Hero,
    SectionTitle,
    Heading,
    Label,
    Body,
    Message,
    Search,
    Button,
    Detail,
    Small,
    Section,
    Mono,
    MonoSmall,
    BadgeCode,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoleStyle {
    pub weight: FontWeight,
    pub size: f32,
    pub line_height: f32,
    pub mono: bool,
}

const fn ui(weight: FontWeight, size: f32, line_height: f32) -> RoleStyle {
    RoleStyle {
        weight,
        size,
        line_height,
        mono: false,
    }
}

const fn mono(size: f32, line_height: f32) -> RoleStyle {
    RoleStyle {
        weight: FontWeight::NORMAL,
        size,
        line_height,
        mono: true,
    }
}

impl TextRole {
    pub const fn style(self) -> RoleStyle {
        match self {
            TextRole::Title => ui(FontWeight::BOLD, 20.0, 24.0),
            TextRole::Hero => ui(FontWeight::SEMIBOLD, 24.0, 29.0),
            TextRole::SectionTitle => ui(FontWeight::SEMIBOLD, 15.0, 18.0),
            TextRole::Heading => ui(FontWeight::SEMIBOLD, 14.0, 17.0),
            TextRole::Label => ui(FontWeight::SEMIBOLD, 13.0, 16.0),
            TextRole::Body => ui(FontWeight::NORMAL, 13.0, 16.0),
            TextRole::Message => ui(FontWeight::NORMAL, 14.0, 21.0),
            TextRole::Search => ui(FontWeight::NORMAL, 16.0, 19.0),
            TextRole::Button => ui(FontWeight::SEMIBOLD, 12.0, 15.0),
            TextRole::Detail => ui(FontWeight::NORMAL, 12.0, 15.0),
            TextRole::Small => ui(FontWeight::NORMAL, 11.0, 13.0),
            TextRole::Section => ui(FontWeight::SEMIBOLD, 11.0, 13.0),
            TextRole::Mono => mono(12.0, 16.0),
            TextRole::MonoSmall => mono(11.0, 13.0),
            TextRole::BadgeCode => ui(FontWeight::BOLD, 7.0, 8.0),
        }
    }
}

impl TextRole {
    pub fn font(self, cx: &App) -> Font {
        Font {
            weight: self.style().weight,
            ..font(self.family(cx))
        }
    }

    fn family(self, cx: &App) -> SharedString {
        let theme = cx.theme();
        if self.style().mono {
            theme.mono_font_family.clone()
        } else {
            theme.font_family.clone()
        }
    }
}

pub trait TextRoleExt: Styled + Sized {
    fn text_role(self, role: TextRole, cx: &App) -> Self {
        let style = role.style();
        self.font_family(role.family(cx))
            .font_weight(style.weight)
            .text_size(px(style.size))
            .line_height(px(style.line_height))
    }
}

impl<E: Styled> TextRoleExt for E {}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [TextRole; 15] = [
        TextRole::Title,
        TextRole::Hero,
        TextRole::SectionTitle,
        TextRole::Heading,
        TextRole::Label,
        TextRole::Body,
        TextRole::Message,
        TextRole::Search,
        TextRole::Button,
        TextRole::Detail,
        TextRole::Small,
        TextRole::Section,
        TextRole::Mono,
        TextRole::MonoSmall,
        TextRole::BadgeCode,
    ];

    #[test]
    fn every_line_is_taller_than_its_text_and_shorter_than_gpuis_default() {
        for role in ALL {
            let style = role.style();
            assert!(style.line_height >= style.size, "{role:?}");
            assert!(style.line_height < style.size * 1.618, "{role:?}");
        }
    }

    #[test]
    fn only_the_mono_roles_use_the_code_font() {
        let mono: Vec<TextRole> = ALL.into_iter().filter(|role| role.style().mono).collect();
        assert_eq!(mono, vec![TextRole::Mono, TextRole::MonoSmall]);
    }
}
