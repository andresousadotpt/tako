use gpui::{App, Bounds, Pixels, Point, SharedString, Size, px, size};
use gpui_component::scroll::{Scrollbar, ScrollbarHandle, ScrollbarMode};

use crate::theme::{TakoTheme, hsla};

const INSET: Pixels = px(4.);

#[derive(Clone)]
struct Inset<Handle>(Handle);

impl<Handle: ScrollbarHandle> ScrollbarHandle for Inset<Handle> {
    fn viewport_bounds(&self) -> Bounds<Pixels> {
        self.0.viewport_bounds().inset(INSET)
    }

    fn offset(&self) -> Point<Pixels> {
        self.0.offset()
    }

    fn set_offset(&self, offset: Point<Pixels>) {
        self.0.set_offset(offset);
    }

    fn content_size(&self) -> Size<Pixels> {
        let content = self.0.content_size();
        size(content.width, content.height - INSET * 2.)
    }
}

pub fn scroll_bar(
    id: impl Into<SharedString>,
    scroll: &(impl ScrollbarHandle + Clone),
    width: Pixels,
    cx: &App,
) -> Scrollbar {
    let thumb = hsla(cx.palette().border_strong);
    Scrollbar::vertical(&Inset(scroll.clone()))
        .id(id.into())
        .mode(ScrollbarMode::Always)
        .styles(|styles| {
            let track = gpui::transparent_black();
            styles
                .track(|style| style.width(width).bg(track))
                .track_hover(|style| style.bg(track))
                .track_active(|style| style.bg(track))
                .thumb(|style| {
                    style
                        .bg(thumb)
                        .width(width)
                        .inset(px(0.))
                        .radius(width / 2.)
                })
                .thumb_hover(|style| style.bg(thumb))
                .thumb_active(|style| style.bg(thumb))
        })
}
