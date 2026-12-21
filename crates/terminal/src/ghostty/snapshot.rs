use std::ffi::{c_int, c_void};
use std::io::{ErrorKind, Read};
use std::ptr;
use std::slice;

use super::owned::Owned;
use super::sys::{self, decoder_option, terminal_data};
use super::{GhosttyCore, NO_IMAGES};
use crate::GridSize;
use crate::core::{BadSnapshot, CoreFailed, SnapshotError, TerminalCore};
use crate::screen::Screen;

struct Restoring {
    decoder: Owned<sys::SnapshotDecoder>,
    core: GhosttyCore,
}

impl GhosttyCore {
    pub(super) fn write_snapshot(&mut self) -> Result<Vec<u8>, SnapshotError> {
        let terminal = self.terminal.raw();
        write_to_vec(|writer| unsafe { sys::ghostty_snapshot_encode(terminal, writer) }).ok_or_else(
            || {
                if self.is_at_ground() {
                    SnapshotError::Failed
                } else {
                    SnapshotError::UnfinishedSequence
                }
            },
        )
    }
}

pub(super) fn restore(
    mut snapshot: &mut dyn Read,
    screen_ready: &mut dyn FnMut(Screen),
) -> Result<GhosttyCore, BadSnapshot> {
    let reader = sys::Reader {
        read: read_snapshot,
        userdata: (&raw mut snapshot).cast(),
    };
    let mut restoring = start(reader).map_err(|CoreFailed| BadSnapshot)?;
    let mut screen = Screen::default();
    restoring.core.read_changed_rows(&mut screen);
    screen_ready(screen);
    loop {
        match unsafe { sys::ghostty_snapshot_decoder_next(restoring.decoder.raw()) } {
            sys::SUCCESS => {}
            sys::NO_VALUE => break,
            _ => return Err(BadSnapshot),
        }
    }
    let Restoring { decoder, core } = restoring;
    drop(decoder);
    Ok(core)
}

fn start(reader: sys::Reader) -> Result<Restoring, CoreFailed> {
    let decoder = Owned::create(sys::ghostty_snapshot_decoder_free, |out| unsafe {
        sys::ghostty_snapshot_decoder_new(ptr::null(), out, reader)
    })?;
    let keeps_unfinished_sequence = true;
    let compresses_scrollback = false;
    let options: [(c_int, *const c_void); 4] = [
        (
            decoder_option::MAX_CONTINUATION_BYTES,
            ptr::from_ref(&crate::UNFINISHED_SEQUENCE_BYTES).cast(),
        ),
        (
            decoder_option::RETAIN_CONTINUATION,
            ptr::from_ref(&keeps_unfinished_sequence).cast(),
        ),
        (
            decoder_option::COMPRESS_HISTORY,
            ptr::from_ref(&compresses_scrollback).cast(),
        ),
        (
            decoder_option::IMAGE_STORAGE_LIMIT,
            ptr::from_ref(&NO_IMAGES).cast(),
        ),
    ];
    for (option, value) in options {
        let code = unsafe { sys::ghostty_snapshot_decoder_set(decoder.raw(), option, value) };
        super::check(code)?;
    }
    let terminal = Owned::create(sys::ghostty_terminal_free, |out| unsafe {
        sys::ghostty_snapshot_decoder_ready(decoder.raw(), out)
    })?;
    let size = size_of_terminal(&terminal)?;
    let core = GhosttyCore::over(terminal, size)?;
    Ok(Restoring { decoder, core })
}

fn size_of_terminal(terminal: &Owned<sys::Terminal>) -> Result<GridSize, CoreFailed> {
    let columns: u16 = read_number(terminal, terminal_data::COLUMNS)?;
    let rows: u16 = read_number(terminal, terminal_data::ROWS)?;
    let width: u32 = read_number(terminal, terminal_data::WIDTH)?;
    let height: u32 = read_number(terminal, terminal_data::HEIGHT)?;
    let per_cell = |pixels: u32, cells: u16| {
        u16::try_from(pixels / u32::from(cells.max(1))).unwrap_or(u16::MAX)
    };
    Ok(super::usable(GridSize {
        columns,
        rows,
        cell_width: per_cell(width, columns),
        cell_height: per_cell(height, rows),
    }))
}

fn read_number<T: Default>(terminal: &Owned<sys::Terminal>, data: c_int) -> Result<T, CoreFailed> {
    let mut number = T::default();
    super::check(unsafe {
        sys::ghostty_terminal_get(terminal.raw(), data, ptr::from_mut(&mut number).cast())
    })?;
    Ok(number)
}

unsafe extern "C" fn read_snapshot(
    source: *mut c_void,
    buffer: *mut u8,
    capacity: usize,
    read: *mut usize,
) -> bool {
    let source = unsafe { &mut *source.cast::<&mut dyn Read>() };
    let buffer = unsafe {
        ptr::write_bytes(buffer, 0, capacity);
        slice::from_raw_parts_mut(buffer, capacity)
    };
    loop {
        match source.read(buffer) {
            Ok(bytes) => {
                unsafe { read.write(bytes) };
                return true;
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(_) => return false,
        }
    }
}

pub(super) fn write_to_vec(write: impl FnOnce(sys::Writer) -> sys::Code) -> Option<Vec<u8>> {
    let mut bytes: Vec<u8> = Vec::new();
    let writer = sys::Writer {
        write: append,
        userdata: (&raw mut bytes).cast(),
    };
    (write(writer) == sys::SUCCESS).then_some(bytes)
}

unsafe extern "C" fn append(target: *mut c_void, data: *const u8, len: usize) -> bool {
    let target = unsafe { &mut *target.cast::<Vec<u8>>() };
    target.extend_from_slice(unsafe { super::effects::borrow(sys::Bytes { ptr: data, len }) });
    true
}
