use std::ffi::{c_int, c_void};
use std::mem;
use std::ptr;

use super::GhosttyCore;
use super::owned::{Owned, check};
use super::snapshot::write_to_vec;
use super::sys::{self, formatter_option, gesture, terminal_data, terminal_option};
use crate::core::{Cell, CoreFailed, SelectBy, SelectStep};
use crate::text::{LINK_BOUNDARIES, find_link, may_open};

pub(super) struct Selecting {
    gesture: *mut sys::Gesture,
    press: Owned<sys::GestureEvent>,
    drag: Owned<sys::GestureEvent>,
}

impl Selecting {
    fn new() -> Result<Selecting, CoreFailed> {
        let event = |kind: c_int| {
            Owned::create(sys::ghostty_selection_gesture_event_free, |out| unsafe {
                sys::ghostty_selection_gesture_event_new(ptr::null(), out, kind)
            })
        };
        let press = event(gesture::PRESS)?;
        let drag = event(gesture::DRAG)?;
        let mut gesture = ptr::null_mut();
        check(unsafe { sys::ghostty_selection_gesture_new(ptr::null(), &raw mut gesture) })?;
        Ok(Selecting {
            gesture,
            press,
            drag,
        })
    }

    pub(super) fn free(self, terminal: *mut sys::Terminal) {
        unsafe { sys::ghostty_selection_gesture_free(self.gesture, terminal) };
    }

    fn apply(
        &self,
        event: &Owned<sys::GestureEvent>,
        terminal: *mut sys::Terminal,
    ) -> Option<sys::Selection> {
        let mut selection = empty_selection();
        let code = unsafe {
            sys::ghostty_selection_gesture_event(
                self.gesture,
                terminal,
                event.raw(),
                &raw mut selection,
            )
        };
        (code == sys::SUCCESS).then_some(selection)
    }
}

impl GhosttyCore {
    pub(super) fn take_select_step(&mut self, step: SelectStep) -> Option<String> {
        match step {
            SelectStep::Start {
                cell,
                into_cell,
                by,
            } => self.start_selection(cell, into_cell, by),
            SelectStep::Extend { cell, into_cell } => self.extend_selection(cell, into_cell),
            SelectStep::Clear => self.clear_selection(),
            SelectStep::Copy => return self.selected_text(),
        }
        None
    }

    fn start_selection(&mut self, cell: Cell, into_cell: f64, by: SelectBy) {
        self.clear_selection();
        let Some(at) = self.grid_ref(cell) else {
            return;
        };
        if self.selecting.is_none() {
            self.selecting = Selecting::new().ok();
        }
        let Some(selecting) = &self.selecting else {
            return;
        };
        let by = match by {
            SelectBy::Cell => gesture::BY_CELL,
            SelectBy::Word => gesture::BY_WORD,
            SelectBy::Line => gesture::BY_LINE,
        };
        let behaviors = sys::GestureBehaviors {
            single_click: by,
            double_click: by,
            triple_click: by,
        };
        set_event(&selecting.press, gesture::OPTION_REF, &at);
        set_event(
            &selecting.press,
            gesture::OPTION_POSITION,
            &self.position(cell, into_cell),
        );
        set_event(&selecting.press, gesture::OPTION_BEHAVIORS, &behaviors);
        let selection = selecting.apply(&selecting.press, self.terminal.raw());
        self.show_selection(selection);
    }

    fn extend_selection(&mut self, cell: Cell, into_cell: f64) {
        let (Some(at), Some(selecting)) = (self.grid_ref(cell), &self.selecting) else {
            return;
        };
        let geometry = sys::GestureGeometry {
            columns: u32::from(self.size.columns),
            cell_width: u32::from(self.size.cell_width),
            padding_left: 0,
            screen_height: u32::from(self.size.rows) * u32::from(self.size.cell_height),
        };
        set_event(&selecting.drag, gesture::OPTION_REF, &at);
        set_event(
            &selecting.drag,
            gesture::OPTION_POSITION,
            &self.position(cell, into_cell),
        );
        set_event(&selecting.drag, gesture::OPTION_GEOMETRY, &geometry);
        let selection = selecting.apply(&selecting.drag, self.terminal.raw());
        self.show_selection(selection);
    }

    fn clear_selection(&mut self) {
        if let Some(selecting) = &self.selecting {
            unsafe {
                sys::ghostty_selection_gesture_reset(selecting.gesture, self.terminal.raw());
            }
        }
        self.show_selection(None);
    }

    fn show_selection(&mut self, selection: Option<sys::Selection>) {
        let value = selection.as_ref().map_or(ptr::null(), ptr::from_ref);
        let _ = self.set_pointer(terminal_option::SELECTION, value.cast());
    }

    fn selected_text(&self) -> Option<String> {
        let selection = self.get(terminal_data::SELECTION, empty_selection())?;
        self.text_of(&selection)
    }

    pub(super) fn find_link_at(&self, cell: Cell) -> Option<String> {
        let at = self.grid_ref(cell)?;
        let address = set_link(&at);
        if !address.is_empty() {
            return String::from_utf8(address)
                .ok()
                .filter(|link| may_open(link));
        }
        let word = self.text_of(&self.word_at(at)?)?;
        find_link(&word).map(str::to_string)
    }

    fn word_at(&self, at: sys::GridRef) -> Option<sys::Selection> {
        let boundaries = LINK_BOUNDARIES.map(u32::from);
        let options = sys::SelectWord {
            size: mem::size_of::<sys::SelectWord>(),
            at,
            boundaries: boundaries.as_ptr(),
            boundaries_len: boundaries.len(),
        };
        let mut word = empty_selection();
        let code = unsafe {
            sys::ghostty_terminal_select_word(
                self.terminal.raw(),
                &raw const options,
                &raw mut word,
            )
        };
        (code == sys::SUCCESS).then_some(word)
    }

    fn text_of(&self, selection: &sys::Selection) -> Option<String> {
        let formatter = Owned::create(sys::ghostty_formatter_free, |out| unsafe {
            sys::ghostty_formatter_terminal_new(ptr::null(), out, self.terminal.raw())
        })
        .ok()?;
        let joins_wrapped_lines = true;
        let set = |option: c_int, value: *const c_void| {
            check(unsafe { sys::ghostty_formatter_set(formatter.raw(), option, value) }).ok()
        };
        set(
            formatter_option::UNWRAP,
            ptr::from_ref(&joins_wrapped_lines).cast(),
        )?;
        set(formatter_option::SELECTION, ptr::from_ref(selection).cast())?;
        let text = write_to_vec(|writer| unsafe {
            sys::ghostty_formatter_format(formatter.raw(), writer)
        })?;
        String::from_utf8(text).ok().filter(|text| !text.is_empty())
    }

    fn grid_ref(&self, cell: Cell) -> Option<sys::GridRef> {
        let mut value = sys::PointValue { padding: [0; 2] };
        value.coordinate = sys::Coordinate {
            column: cell.column.min(self.size.columns - 1),
            row: u32::from(cell.row.min(self.size.rows - 1)),
        };
        let point = sys::Point {
            tag: sys::POINT_VIEWPORT,
            value,
        };
        let mut at = empty_ref();
        let code =
            unsafe { sys::ghostty_terminal_grid_ref(self.terminal.raw(), point, &raw mut at) };
        (code == sys::SUCCESS).then_some(at)
    }

    fn position(&self, cell: Cell, into_cell: f64) -> sys::SurfacePosition {
        sys::SurfacePosition {
            x: (f64::from(cell.column) + into_cell.clamp(0.0, 1.0))
                * f64::from(self.size.cell_width),
            y: (f64::from(cell.row) + 0.5) * f64::from(self.size.cell_height),
        }
    }
}

fn set_link(at: &sys::GridRef) -> Vec<u8> {
    super::encode::to_vec(|buffer, len, written| unsafe {
        sys::ghostty_grid_ref_hyperlink_uri(ptr::from_ref(at), buffer, len, written)
    })
}

fn set_event<T>(event: &Owned<sys::GestureEvent>, option: c_int, value: &T) {
    unsafe {
        sys::ghostty_selection_gesture_event_set(event.raw(), option, ptr::from_ref(value).cast());
    }
}

fn empty_ref() -> sys::GridRef {
    sys::GridRef {
        node: ptr::null_mut(),
        column: 0,
        row: 0,
    }
}

fn empty_selection() -> sys::Selection {
    sys::Selection {
        start: empty_ref(),
        end: empty_ref(),
        rectangle: false,
    }
}
