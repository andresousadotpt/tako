use gpui::{
    AnyView, App, AppContext, Context, EmptyView, InteractiveElement, IntoElement, ParentElement,
    Render, SharedString, Size, Styled, Window, div, px,
};
use tako_terminal::{Address, read_address};

use crate::labels;
use crate::parts::link_box::{Room, link_box, place_box};
use crate::parts::terminal::cell_width;
use crate::session_view::THREAD_WIDTH;

const HALF_A_LINE: f32 = 11.;
const FROM_THE_POINTER: f32 = 12.;

struct AddressBox {
    address: Address,
}

pub fn address_box(address: &SharedString, _: &mut Window, cx: &mut App) -> AnyView {
    if stays_in_the_message(address) {
        return cx.new(|_| EmptyView).into();
    }
    let address = read_address(address.as_bytes());
    cx.new(|_| AddressBox { address }).into()
}

fn stays_in_the_message(address: &str) -> bool {
    address.starts_with('#')
}

fn room_at_the_pointer(window: &Window, cx: &App) -> Room {
    let pointer = window.mouse_position();
    let Size { width, height } = window.viewport_size();
    Room {
        width: f32::from(width).min(THREAD_WIDTH),
        height: height.into(),
        character: cell_width(window, cx).into(),
        link_left: pointer.x.into(),
        link_top: f32::from(pointer.y) - HALF_A_LINE,
        link_bottom: f32::from(pointer.y) + HALF_A_LINE,
    }
}

impl Render for AddressBox {
    fn render(&mut self, window: &mut Window, cx: &mut Context<AddressBox>) -> impl IntoElement {
        let room = room_at_the_pointer(window, cx);
        let place = place_box(&self.address.text, &room);
        let hint = labels::what_a_click_does(&self.address);
        div().children(place.map(|place| {
            link_box(place, hint, cx)
                .m(px(FROM_THE_POINTER))
                .debug_selector(|| format!("address {}", self.address.text))
        }))
    }
}
