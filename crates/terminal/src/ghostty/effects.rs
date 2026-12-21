use std::ffi::{c_int, c_void};
use std::mem;
use std::slice;

use super::sys::{self, terminal_option};
use crate::GridSize;

const ANSWER_BYTES: usize = 64 * 1024;
const PROGRAM_AND_VERSION: &str = concat!("tako ", env!("CARGO_PKG_VERSION"));

pub(super) struct Effects {
    pub(super) answer: Vec<u8>,
    pub(super) title_changed: bool,
    pub(super) copies: Vec<String>,
    pub(super) size: GridSize,
    pub(super) color_scheme: Option<c_int>,
}

impl Effects {
    pub(super) fn new(size: GridSize) -> Effects {
        Effects {
            answer: Vec::new(),
            title_changed: false,
            copies: Vec::new(),
            size,
            color_scheme: None,
        }
    }
}

pub(super) fn callbacks() -> [(c_int, *const c_void); 6] {
    [
        (terminal_option::WRITE_PTY, write_pty as *const c_void),
        (terminal_option::XTVERSION, program_version as *const c_void),
        (
            terminal_option::TITLE_CHANGED,
            title_changed as *const c_void,
        ),
        (terminal_option::SIZE, report_size as *const c_void),
        (
            terminal_option::COLOR_SCHEME,
            report_color_scheme as *const c_void,
        ),
        (
            terminal_option::CLIPBOARD_WRITE,
            write_clipboard as *const c_void,
        ),
    ]
}

pub(super) unsafe fn borrow<'a>(bytes: sys::Bytes) -> &'a [u8] {
    if bytes.ptr.is_null() {
        return &[];
    }
    unsafe { slice::from_raw_parts(bytes.ptr, bytes.len) }
}

unsafe extern "C" fn write_pty(
    _: *mut sys::Terminal,
    effects: *mut c_void,
    data: *const u8,
    len: usize,
) {
    let effects = unsafe { &mut *effects.cast::<Effects>() };
    let data = unsafe { borrow(sys::Bytes { ptr: data, len }) };
    if effects.answer.len() + data.len() <= ANSWER_BYTES {
        effects.answer.extend_from_slice(data);
    }
}

unsafe extern "C" fn program_version(_: *mut sys::Terminal, _: *mut c_void) -> sys::Bytes {
    sys::Bytes::of(PROGRAM_AND_VERSION.as_bytes())
}

unsafe extern "C" fn title_changed(_: *mut sys::Terminal, effects: *mut c_void) {
    unsafe { &mut *effects.cast::<Effects>() }.title_changed = true;
}

unsafe extern "C" fn report_size(
    _: *mut sys::Terminal,
    effects: *mut c_void,
    out: *mut sys::ReportedSize,
) -> bool {
    let size = unsafe { &*effects.cast::<Effects>() }.size;
    let reported = sys::ReportedSize {
        rows: size.rows,
        columns: size.columns,
        cell_width: u32::from(size.cell_width),
        cell_height: u32::from(size.cell_height),
    };
    unsafe { out.write(reported) };
    true
}

unsafe extern "C" fn report_color_scheme(
    _: *mut sys::Terminal,
    effects: *mut c_void,
    out: *mut c_int,
) -> bool {
    let Some(scheme) = unsafe { &*effects.cast::<Effects>() }.color_scheme else {
        return false;
    };
    unsafe { out.write(scheme) };
    true
}

unsafe extern "C" fn write_clipboard(
    _: *mut sys::Terminal,
    effects: *mut c_void,
    write: *const sys::ClipboardWrite,
) {
    let effects = unsafe { &mut *effects.cast::<Effects>() };
    let request = unsafe { &*write };
    let result = match unsafe { text_to_copy(request) } {
        Some(text) => {
            effects.copies = vec![text];
            sys::CLIPBOARD_SUCCESS
        }
        None => sys::CLIPBOARD_DENIED,
    };
    let reply = sys::ClipboardReply {
        size: mem::size_of::<sys::ClipboardReply>(),
        result,
        remember: false,
    };
    if let Some(send) = request.reply {
        unsafe { send(write, &raw const reply) };
    }
}

unsafe fn text_to_copy(request: &sys::ClipboardWrite) -> Option<String> {
    if request.location != sys::CLIPBOARD_STANDARD || request.contents.is_null() {
        return None;
    }
    let contents = unsafe { slice::from_raw_parts(request.contents, request.contents_len) };
    let text = contents
        .iter()
        .find(|content| unsafe { borrow(content.mime) }.starts_with(b"text/plain"))?;
    let text = unsafe { borrow(text.data) };
    let is_right_size = !text.is_empty() && text.len() <= crate::CLIPBOARD_BYTES;
    is_right_size
        .then(|| String::from_utf8(text.to_vec()).ok())
        .flatten()
}
