mod effects;
mod encode;
mod links;
mod owned;
mod select;
mod snapshot;
mod sys;
mod view;

use std::ffi::{CStr, c_int, c_void};
use std::io::Read;
use std::mem;
use std::ptr::{self, NonNull};

use crate::core::{
    BadSnapshot, Cell, CoreFailed, Link, Request, Scroll, SelectStep, SnapshotError, TerminalCore,
    UnsafePaste,
};
use crate::input::Input;
use crate::screen::{Modes, Screen};
use crate::text::clean_name;
use crate::{GridSize, Rgb, TerminalColors};
use effects::Effects;
use encode::Encoders;
use owned::{Owned, check};
use select::Selecting;
use sys::{terminal_data, terminal_option};
use view::View;

const NO_IMAGES: u64 = 0;
const TERMINFO_NAME: &str = "xterm-256color";
const ERASE_SCROLLBACK: &str = "\x1b[3J";

pub fn library_version() -> &'static str {
    let version = unsafe { CStr::from_ptr(sys::ghostty_version()) };
    version.to_str().unwrap_or("unknown")
}

pub fn columns_of(character: char) -> u16 {
    u16::from(unsafe { sys::ghostty_unicode_codepoint_width(u32::from(character)) })
}

pub struct GhosttyCore {
    selecting: Option<Selecting>,
    view: Option<View>,
    encoders: Option<Encoders>,
    terminal: Owned<sys::Terminal>,
    effects: NonNull<Effects>,
    size: GridSize,
}

impl Drop for GhosttyCore {
    fn drop(&mut self) {
        if let Some(selecting) = self.selecting.take() {
            selecting.free(self.terminal.raw());
        }
        let _ = self.set_pointer(terminal_option::USERDATA, ptr::null());
        self.terminal.free_now();
        drop(unsafe { Box::from_raw(self.effects.as_ptr()) });
    }
}

impl GhosttyCore {
    fn over(terminal: Owned<sys::Terminal>, size: GridSize) -> Result<GhosttyCore, CoreFailed> {
        let effects = Box::new(Effects::new(size));
        let mut core = GhosttyCore {
            selecting: None,
            view: None,
            encoders: None,
            terminal,
            effects: NonNull::from(Box::leak(effects)),
            size,
        };
        core.configure()?;
        Ok(core)
    }

    fn configure(&mut self) -> Result<(), CoreFailed> {
        self.set_pointer(
            terminal_option::USERDATA,
            self.effects.as_ptr().cast_const().cast(),
        )?;
        for (option, callback) in effects::callbacks() {
            self.set_pointer(option, callback)?;
        }
        self.set(
            terminal_option::SCROLLBACK_MAX_LINES,
            &crate::SCROLLBACK_LINES,
        )?;
        self.set(
            terminal_option::SCROLLBACK_MAX_BYTES,
            &crate::SCROLLBACK_BYTES,
        )?;
        self.set(
            terminal_option::CONTINUATION_MAX_BYTES,
            &crate::UNFINISHED_SEQUENCE_BYTES,
        )?;
        self.set(
            terminal_option::CLIPBOARD_WRITE_MAX_BYTES,
            &crate::CLIPBOARD_BYTES,
        )?;
        self.set(terminal_option::IMAGE_STORAGE_LIMIT, &NO_IMAGES)?;
        self.set(
            terminal_option::TERMINFO_NAME,
            &sys::Bytes::of(TERMINFO_NAME.as_bytes()),
        )
    }

    fn set<T>(&mut self, option: c_int, value: &T) -> Result<(), CoreFailed> {
        self.set_pointer(option, ptr::from_ref(value).cast())
    }

    fn set_pointer(&mut self, option: c_int, value: *const c_void) -> Result<(), CoreFailed> {
        check(unsafe { sys::ghostty_terminal_set(self.terminal.raw(), option, value) })
    }

    fn get<T>(&self, data: c_int, mut out: T) -> Option<T> {
        let code = unsafe {
            sys::ghostty_terminal_get(self.terminal.raw(), data, ptr::from_mut(&mut out).cast())
        };
        (code == sys::SUCCESS).then_some(out)
    }

    fn mode(&self, mode: u16) -> bool {
        let asked = sys::ModeValue { mode, value: false };
        self.get(terminal_data::MODE, asked)
            .is_some_and(|mode| mode.value)
    }

    fn is_at_ground(&self) -> bool {
        self.get(terminal_data::AT_GROUND, false).unwrap_or(false)
    }

    fn is_full_screen(&self) -> bool {
        self.get(terminal_data::ACTIVE_SCREEN, 0) == Some(sys::ALTERNATE_SCREEN)
    }

    fn modes(&self) -> Modes {
        Modes {
            full_screen: self.is_full_screen(),
            takes_mouse: self
                .get(terminal_data::MOUSE_TRACKING, false)
                .unwrap_or(false),
            bracketed_paste: self.mode(sys::MODE_BRACKETED_PASTE),
        }
    }

    fn title(&self) -> String {
        let title = self.get(terminal_data::TITLE, sys::Bytes::EMPTY);
        let bytes = title.map_or(&[][..], |title| unsafe { effects::borrow(title) });
        clean_name(&String::from_utf8_lossy(bytes))
    }

    fn effects(&mut self) -> &mut Effects {
        unsafe { self.effects.as_mut() }
    }

    fn report_size_as(&mut self, size: GridSize) {
        self.effects().size = size;
    }

    fn take_requests(&mut self) -> Vec<Request> {
        let title = mem::take(&mut self.effects().title_changed).then(|| self.title());
        let effects = self.effects();
        let answer = mem::take(&mut effects.answer);
        let copies = mem::take(&mut effects.copies);
        let answer = (!answer.is_empty()).then_some(Request::Answer(answer));
        answer
            .into_iter()
            .chain(title.map(Request::Title))
            .chain(copies.into_iter().map(Request::CopyToClipboard))
            .collect()
    }

    fn color_scheme_report(&self, scheme: c_int) -> Option<Request> {
        let report = encode::to_vec(|buffer, len, written| unsafe {
            sys::ghostty_color_scheme_report_encode(scheme, buffer, len, written)
        });
        (!report.is_empty()).then_some(Request::Answer(report))
    }
}

impl TerminalCore for GhosttyCore {
    fn new(size: GridSize) -> Result<Self, CoreFailed> {
        let size = usable(size);
        let terminal = Owned::create(sys::ghostty_terminal_free, |out| unsafe {
            sys::ghostty_terminal_new(ptr::null(), out, size.columns, size.rows)
        })?;
        let mut core = GhosttyCore::over(terminal, size)?;
        core.resize(size);
        Ok(core)
    }

    fn feed(&mut self, output: &[u8]) -> Vec<Request> {
        unsafe {
            sys::ghostty_terminal_vt_write(self.terminal.raw(), output.as_ptr(), output.len());
        }
        self.take_requests()
    }

    fn resize(&mut self, size: GridSize) -> Vec<Request> {
        let size = usable(size);
        self.report_size_as(size);
        let code = unsafe {
            sys::ghostty_terminal_resize(
                self.terminal.raw(),
                size.columns,
                size.rows,
                u32::from(size.cell_width),
                u32::from(size.cell_height),
            )
        };
        if code == sys::SUCCESS {
            self.size = size;
        } else {
            self.report_size_as(self.size);
        }
        self.take_requests()
    }

    fn set_colors(&mut self, colors: &TerminalColors) -> Vec<Request> {
        let mut palette = [sys::Color::default(); 256];
        unsafe { sys::ghostty_color_palette_default(palette.as_mut_ptr()) };
        for (slot, color) in palette.iter_mut().zip(colors.colors) {
            *slot = to_library_color(color);
        }
        let _ = self.set(terminal_option::TEXT_COLOR, &to_library_color(colors.text));
        let _ = self.set(
            terminal_option::BACKGROUND_COLOR,
            &to_library_color(colors.background),
        );
        let _ = self.set(
            terminal_option::CURSOR_COLOR,
            &to_library_color(colors.cursor),
        );
        let _ = self.set(terminal_option::PALETTE, &palette);

        let scheme = if colors.dark { sys::DARK } else { sys::LIGHT };
        let changed = self.effects().color_scheme.replace(scheme) != Some(scheme);
        let report = (changed && self.mode(sys::MODE_REPORT_COLOR_SCHEME))
            .then(|| self.color_scheme_report(scheme));
        report.flatten().into_iter().collect()
    }

    fn is_mid_drawing(&self) -> bool {
        self.mode(sys::MODE_DRAWS_IN_ONE_GO)
    }

    fn read_changed_rows(&mut self, screen: &mut Screen) {
        let size = self.size;
        let modes = self.modes();
        let scrollbar = self.get(terminal_data::SCROLLBAR, sys::Scrollbar::default());
        if self.view.is_none() {
            self.view = View::new().ok();
        }
        let Some(view) = &mut self.view else {
            return;
        };
        if view.read(self.terminal.raw(), size, screen).is_err() {
            screen.read_every_row_next_time();
        }
        screen.modes = modes;
        if let Some(scrollbar) = scrollbar {
            screen.scroll.lines = scrollbar.total;
            screen.scroll.first_shown = scrollbar.offset;
        }
    }

    fn scroll(&mut self, by: Scroll) {
        let (tag, delta) = match by {
            Scroll::Lines(lines) => (sys::SCROLL_DELTA, lines),
            Scroll::Top => (sys::SCROLL_TOP, 0),
            Scroll::Bottom => (sys::SCROLL_BOTTOM, 0),
        };
        let mut value = sys::ScrollValue { padding: [0; 2] };
        value.delta = delta;
        unsafe {
            sys::ghostty_terminal_scroll_viewport(
                self.terminal.raw(),
                sys::ScrollViewport { tag, value },
            );
        }
    }

    fn encode(&mut self, input: Input) -> Result<Vec<u8>, UnsafePaste> {
        self.encode_input(input)
    }

    fn select(&mut self, step: SelectStep) -> Option<String> {
        self.take_select_step(step)
    }

    fn link_at(&self, cell: Cell) -> Option<Link> {
        self.find_link_at(cell)
    }

    fn snapshot(&mut self) -> Result<Vec<u8>, SnapshotError> {
        self.write_snapshot()
    }

    fn restore(
        snapshot: &mut dyn Read,
        screen_ready: &mut dyn FnMut(Screen),
    ) -> Result<Self, BadSnapshot> {
        snapshot::restore(snapshot, screen_ready)
    }

    fn clear(&mut self) -> Option<Vec<u8>> {
        if !self.is_at_ground() {
            return None;
        }
        if self.is_full_screen() {
            return Some(Vec::new());
        }
        let rows_above = self.get(terminal_data::CURSOR_ROW, 0_u16).unwrap_or(0);
        let mut sequence = String::new();
        if rows_above > 0 {
            sequence += &scroll_text_up(rows_above);
            sequence += &move_cursor_up(rows_above);
        }
        sequence += ERASE_SCROLLBACK;
        let sequence = sequence.into_bytes();
        self.feed(&sequence);
        Some(sequence)
    }

    fn compress(&mut self) {
        let mut result = 0;
        unsafe {
            sys::ghostty_terminal_compress(self.terminal.raw(), sys::COMPRESS_FULL, &mut result);
        }
    }
}

fn scroll_text_up(rows: u16) -> String {
    format!("\x1b[{rows}S")
}

fn move_cursor_up(rows: u16) -> String {
    format!("\x1b[{rows}A")
}

fn usable(size: GridSize) -> GridSize {
    GridSize {
        columns: size.columns.max(1),
        rows: size.rows.max(1),
        cell_width: size.cell_width.max(1),
        cell_height: size.cell_height.max(1),
    }
}

fn to_library_color(color: Rgb) -> sys::Color {
    sys::Color {
        red: color.red,
        green: color.green,
        blue: color.blue,
    }
}

fn from_library_color(color: sys::Color) -> Rgb {
    Rgb {
        red: color.red,
        green: color.green,
        blue: color.blue,
    }
}

#[cfg(all(test, target_os = "macos"))]
mod layout_tests;
