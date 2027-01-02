use std::sync::{Arc, LazyLock};

use gpui::{
    AnyElement, App, Image, ImageFormat, IntoElement, ObjectFit, ParentElement, Styled,
    StyledImage, div, img, px,
};
use tako_protocol::bot::{BotId, Face};

use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

macro_rules! drawn {
    ($file:literal) => {
        LazyLock::new(|| {
            let svg = include_bytes!(concat!("../../../../assets/faces/", $file));
            Arc::new(Image::from_bytes(ImageFormat::Svg, svg.to_vec()))
        })
    };
}

static ROBOT: LazyLock<Arc<Image>> = drawn!("robot.svg");
static CAT: LazyLock<Arc<Image>> = drawn!("cat.svg");
static GHOST: LazyLock<Arc<Image>> = drawn!("ghost.svg");
static FROG: LazyLock<Arc<Image>> = drawn!("frog.svg");

pub fn face(bot: &BotId, face: &Face, side: f32, cx: &App) -> AnyElement {
    let drawn: &LazyLock<Arc<Image>> = match face {
        Face::Robot => &ROBOT,
        Face::Cat => &CAT,
        Face::Ghost => &GHOST,
        Face::Frog => &FROG,
        Face::Initials => return initials(bot, side, cx),
        Face::Image(path) => {
            return img(path.clone())
                .object_fit(ObjectFit::Cover)
                .flex_none()
                .size(px(side))
                .rounded_full()
                .into_any_element();
        }
    };
    img(Arc::clone(drawn))
        .flex_none()
        .size(px(side))
        .into_any_element()
}

fn initials(bot: &BotId, side: f32, cx: &App) -> AnyElement {
    let palette = cx.palette();
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(side))
        .rounded_full()
        .bg(hsla(palette.nav_highlight))
        .text_role(TextRole::Label, cx)
        .text_size(px(side * 0.36))
        .text_color(hsla(palette.text_soft))
        .child(initials_of(&bot.name))
        .into_any_element()
}

fn initials_of(name: &str) -> String {
    let first_letters = name.split('-').filter_map(|word| word.chars().next());
    first_letters.take(2).flat_map(char::to_uppercase).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_words_give_two_initials() {
        assert_eq!(initials_of("pr-watcher"), "PW");
        assert_eq!(initials_of("nightly-sync-tests"), "NS");
        assert_eq!(initials_of("helper"), "H");
    }
}
