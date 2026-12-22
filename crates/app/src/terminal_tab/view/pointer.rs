use std::time::Duration;

use gpui::{
    Context, CursorStyle, Hitbox, Modifiers, ModifiersChangedEvent, MouseButton, MouseDownEvent,
    MouseExitEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollEvent, Task, WeakEntity,
    Window,
};
use tako_app::terminal::{AskedBy, Command, Wheel};
use tako_terminal::{Link, MouseAction, MouseEvent, Scroll, SelectBy, SelectStep};

use super::TerminalView;
use crate::parts::terminal::{Beyond, Pointed, row_height};

const BETWEEN_TWO_SCROLLS: Duration = Duration::from_millis(50);

#[derive(Default)]
pub(super) struct Pointer {
    pub(super) over: Option<Pointed>,
    held: Held,
    scrolling: Option<Task<()>>,
}

#[derive(Default, Clone, PartialEq)]
enum Held {
    #[default]
    Nothing,
    Selection,
    Program(tako_terminal::MouseButton),
    Link(Link),
}

pub(super) fn listen(view: &WeakEntity<TerminalView>, hitbox: &Hitbox, window: &mut Window) {
    window.on_mouse_event({
        let (view, hitbox) = (view.clone(), hitbox.clone());
        move |event: &MouseDownEvent, phase, window, cx| {
            if phase.bubble() && hitbox.is_hovered(window) {
                view.update(cx, |view, cx| view.on_mouse_down(event, window, cx))
                    .ok();
            }
        }
    });
    window.on_mouse_event({
        let (view, hitbox) = (view.clone(), hitbox.clone());
        move |event: &MouseMoveEvent, phase, window, cx| {
            if phase.bubble() {
                let is_over = hitbox.is_hovered(window);
                view.update(cx, |view, cx| view.on_mouse_move(event, is_over, cx))
                    .ok();
            }
        }
    });
    window.on_mouse_event({
        let view = view.clone();
        move |event: &MouseUpEvent, phase, _, cx| {
            if phase.bubble() {
                view.update(cx, |view, _| view.on_mouse_up(event)).ok();
            }
        }
    });
    window.on_mouse_event({
        let view = view.clone();
        move |_: &MouseExitEvent, phase, _, cx| {
            if phase.bubble() {
                view.update(cx, |view, cx| view.pointer_left(cx)).ok();
            }
        }
    });
}

impl TerminalView {
    pub(super) fn forget_the_pointer(&mut self) {
        self.pointer = Pointer::default();
    }

    pub(super) fn pointer_look(&self, window: &Window) -> CursorStyle {
        if self.link_with_its_address().is_some_and(|link| link.opens) {
            CursorStyle::PointingHand
        } else if self.program_takes_the_mouse(window.modifiers()) {
            CursorStyle::Arrow
        } else {
            CursorStyle::IBeam
        }
    }

    pub(super) fn on_modifiers(
        &mut self,
        event: &ModifiersChangedEvent,
        _: &mut Window,
        cx: &mut Context<TerminalView>,
    ) {
        if event.modifiers.platform && self.pointer.held == Held::Nothing {
            self.find_link(AskedBy::ThePointer);
        } else if !event.modifiers.platform {
            self.forget_the_link(cx);
        }
        cx.notify();
    }

    pub(super) fn on_wheel(
        &mut self,
        event: &ScrollEvent,
        _: &mut Window,
        cx: &mut Context<TerminalView>,
    ) {
        let row = row_height();
        self.wheel += event.delta.pixel_delta(row).y;
        let lines = (self.wheel / row).trunc();
        if lines != 0. {
            self.wheel -= row * lines;
            self.turn_the_wheel(-(lines as isize), event);
        }
        cx.stop_propagation();
    }

    fn turn_the_wheel(&self, lines: isize, event: &ScrollEvent) {
        if self.has_ended {
            return self.send(Command::Scroll(Scroll::Lines(lines)));
        }
        let at = self.pointed(event.position);
        let (x, y) = at.map_or((0., 0.), |at| self.pixels_of(at));
        self.send(Command::Wheel(Wheel {
            lines,
            x,
            y,
            modifiers: terminal_modifiers(event.modifiers),
        }));
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<TerminalView>,
    ) {
        self.focus.focus(window, cx);
        let Some(at) = self.pointed(event.position) else {
            return;
        };
        if self.pointer.held != Held::Nothing {
            return;
        }
        let button = terminal_button(event.button);
        if event.modifiers.platform {
            let shown = self.link_with_its_address().cloned();
            let link = shown.filter(|_| event.button == MouseButton::Left);
            self.pointer.held = link.map_or(Held::Nothing, Held::Link);
        } else if let Some(button) =
            button.filter(|_| self.program_takes_the_mouse(event.modifiers))
        {
            self.pointer.held = Held::Program(button);
            self.tell_the_program(MouseAction::Press(button), at, event.modifiers);
        } else if event.button == MouseButton::Left {
            self.pointer.held = Held::Selection;
            self.send(Command::Select(SelectStep::Start {
                cell: at.cell,
                into_cell: at.into_column.into(),
                by: select_by(event.click_count),
            }));
        }
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        is_over: bool,
        cx: &mut Context<TerminalView>,
    ) {
        if event.pressed_button.is_none() && self.pointer.held != Held::Nothing {
            self.let_go(event.position, event.modifiers);
        }
        let Some(at) = self.pointed(event.position) else {
            return;
        };
        match self.pointer.held.clone() {
            Held::Selection => self.drag_the_selection(at, cx),
            Held::Program(button) => {
                self.tell_the_program(MouseAction::Move(Some(button)), at, event.modifiers);
            }
            Held::Link(_) => {}
            Held::Nothing if !is_over => self.pointer_left(cx),
            Held::Nothing => {
                let moved =
                    self.pointer.over.replace(at).map(|before| before.cell) != Some(at.cell);
                if event.modifiers.platform {
                    if moved || self.links.asked != Some(at.cell) {
                        self.find_link(AskedBy::ThePointer);
                    }
                    return;
                }
                self.forget_the_link(cx);
                if event.pressed_button.is_none() && self.program_takes_the_mouse(event.modifiers) {
                    self.tell_the_program(MouseAction::Move(None), at, event.modifiers);
                }
            }
        }
    }

    fn on_mouse_up(&mut self, event: &MouseUpEvent) {
        let is_the_held_button = match &self.pointer.held {
            Held::Nothing => false,
            Held::Program(button) => terminal_button(event.button) == Some(*button),
            Held::Selection | Held::Link(_) => event.button == MouseButton::Left,
        };
        if is_the_held_button {
            self.let_go(event.position, event.modifiers);
        }
    }

    fn let_go(&mut self, position: Point<Pixels>, modifiers: Modifiers) {
        self.pointer.scrolling = None;
        let held = std::mem::take(&mut self.pointer.held);
        let Some(at) = self.pointed(position) else {
            return;
        };
        match held {
            Held::Program(button) => {
                self.tell_the_program(MouseAction::Release(button), at, modifiers);
            }
            Held::Link(link) if link.covers(at.cell) && at.beyond == Beyond::Inside => {
                self.pointer.over = Some(at);
                self.links.clicked = Some(link.address);
                self.find_link(AskedBy::AClick);
            }
            Held::Link(_) | Held::Selection | Held::Nothing => {}
        }
    }

    fn pointer_left(&mut self, cx: &mut Context<TerminalView>) {
        self.pointer.over = None;
        self.forget_the_link(cx);
    }

    fn drag_the_selection(&mut self, at: Pointed, cx: &mut Context<TerminalView>) {
        self.pointer.over = Some(at);
        self.extend_the_selection(at);
        if at.beyond == Beyond::Inside {
            self.pointer.scrolling = None;
        } else if self.pointer.scrolling.is_none() {
            self.pointer.scrolling = Some(keep_scrolling(cx));
        }
    }

    fn extend_the_selection(&self, at: Pointed) {
        self.send(Command::Select(SelectStep::Extend {
            cell: at.cell,
            into_cell: at.into_column.into(),
        }));
    }

    fn scroll_the_selection(&self) {
        let Some(at) = self.pointer.over else {
            return;
        };
        let line = match at.beyond {
            Beyond::Above => -1,
            Beyond::Inside => return,
            Beyond::Below => 1,
        };
        self.send(Command::Scroll(Scroll::Lines(line)));
        self.extend_the_selection(at);
    }

    fn program_takes_the_mouse(&self, modifiers: Modifiers) -> bool {
        let asks = self
            .live
            .as_ref()
            .is_some_and(|live| live.read_screen(|screen| screen.modes.takes_mouse));
        asks && !self.has_ended && !modifiers.shift && !modifiers.platform
    }

    fn tell_the_program(&self, action: MouseAction, at: Pointed, modifiers: Modifiers) {
        let (x, y) = self.pixels_of(at);
        self.send(Command::Mouse(MouseEvent {
            action,
            x,
            y,
            modifiers: terminal_modifiers(modifiers),
        }));
    }

    fn pointed(&self, position: Point<Pixels>) -> Option<Pointed> {
        self.grid
            .borrow()
            .cell_under(position, self.area?, self.size?)
    }

    fn pixels_of(&self, at: Pointed) -> (f32, f32) {
        let (width, height) = self
            .size
            .map_or((0, 0), |size| (size.cell_width, size.cell_height));
        (
            (f32::from(at.cell.column) + at.into_column) * f32::from(width),
            (f32::from(at.cell.row) + at.into_row) * f32::from(height),
        )
    }
}

fn keep_scrolling(cx: &mut Context<TerminalView>) -> Task<()> {
    cx.spawn(async move |view, cx| {
        loop {
            cx.background_executor().timer(BETWEEN_TWO_SCROLLS).await;
            if view
                .update(cx, |view, _| view.scroll_the_selection())
                .is_err()
            {
                return;
            }
        }
    })
}

fn select_by(clicks: usize) -> SelectBy {
    match clicks.saturating_sub(1) % 3 {
        0 => SelectBy::Cell,
        1 => SelectBy::Word,
        _ => SelectBy::Line,
    }
}

fn terminal_button(button: MouseButton) -> Option<tako_terminal::MouseButton> {
    match button {
        MouseButton::Left => Some(tako_terminal::MouseButton::Left),
        MouseButton::Right => Some(tako_terminal::MouseButton::Right),
        MouseButton::Middle => Some(tako_terminal::MouseButton::Middle),
        _ => None,
    }
}

fn terminal_modifiers(modifiers: Modifiers) -> tako_terminal::Modifiers {
    tako_terminal::Modifiers {
        shift: modifiers.shift,
        control: modifiers.control,
        option: modifiers.alt,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn more_clicks_select_more_and_start_over() {
        let picked: Vec<SelectBy> = (1..=4).map(select_by).collect();
        assert_eq!(
            picked,
            [
                SelectBy::Cell,
                SelectBy::Word,
                SelectBy::Line,
                SelectBy::Cell
            ]
        );
    }
}
