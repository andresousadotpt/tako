use gpui::{Context, InteractiveElement, IntoElement, Size, Styled, px};
use tako_app::terminal::{AskedBy, Command, LinkQuestion};
use tako_terminal::{Cell, Link};

use super::TerminalView;
use crate::labels;
use crate::parts::link_box::{Place, Room, link_box, place_box};
use crate::parts::terminal::row_top;

#[derive(Default)]
pub(super) struct Links {
    pub(super) shown: Option<Link>,
    pub(super) asked: Option<Cell>,
    pub(super) clicked: Option<String>,
}

impl TerminalView {
    pub(super) fn find_link(&mut self, asked_by: AskedBy) {
        if let Some(at) = self.pointer.over {
            self.links.asked = Some(at.cell);
            self.send(Command::FindLink(LinkQuestion {
                cell: at.cell,
                asked_by,
            }));
        }
    }

    pub(super) fn forget_the_link(&mut self, cx: &mut Context<TerminalView>) {
        self.links.asked = None;
        if self.links.shown.take().is_some() {
            cx.notify();
        }
    }

    pub(super) fn check_the_link(&mut self) {
        if self.links.shown.is_some() {
            self.find_link(AskedBy::NewOutput);
        }
    }

    pub(super) fn on_link(
        &mut self,
        question: LinkQuestion,
        link: Option<Link>,
        cx: &mut Context<TerminalView>,
    ) {
        if question.asked_by == AskedBy::AClick {
            self.open_what_you_saw(link.as_ref(), cx);
        }
        if self.links.asked != Some(question.cell) {
            return;
        }
        let shown = match question.asked_by {
            AskedBy::ThePointer => link,
            AskedBy::NewOutput | AskedBy::AClick => link.filter(|link| {
                let shown = self.links.shown.as_ref();
                shown.is_some_and(|shown| shown.address == link.address)
            }),
        };
        if shown.is_none() {
            self.links.asked = None;
        }
        if self.links.shown != shown {
            self.links.shown = shown;
            cx.notify();
        }
    }

    fn open_what_you_saw(&mut self, link: Option<&Link>, cx: &mut Context<TerminalView>) {
        let clicked = self.links.clicked.take();
        if let Some(link) =
            link.filter(|link| link.opens && Some(&link.address) == clicked.as_ref())
        {
            cx.open_url(&link.address);
        }
    }

    pub(super) fn link_with_its_address(&self) -> Option<&Link> {
        self.link_and_place().map(|(link, _)| link)
    }

    fn link_and_place(&self) -> Option<(&Link, Place)> {
        let link = self.links.shown.as_ref()?;
        let place = place_box(&link.address, &self.room_around(link)?)?;
        Some((link, place))
    }

    pub(super) fn link_box(&self, cx: &Context<TerminalView>) -> Option<impl IntoElement> {
        let (link, place) = self.link_and_place()?;
        let left_and_top = (px(place.left), px(place.top));
        Some(
            link_box(place, labels::what_a_link_does(link), cx)
                .debug_selector(|| "link-address".to_string())
                .absolute()
                .left(left_and_top.0)
                .top(left_and_top.1),
        )
    }

    fn room_around(&self, link: &Link) -> Option<Room> {
        let Size { width, height } = self.area?.size;
        let grid = self.grid.borrow();
        let (first, last) = (link.cells.first()?, link.cells.last()?);
        Some(Room {
            width: width.into(),
            height: height.into(),
            character: grid.cell_width().map(f32::from)?,
            link_left: grid.column_left(last.columns.start),
            link_top: row_top(first.row),
            link_bottom: row_top(last.row + 1),
        })
    }
}
