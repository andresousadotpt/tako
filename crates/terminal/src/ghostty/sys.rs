use std::ffi::{c_char, c_int, c_void};
use std::ptr;

pub(super) type Code = c_int;
pub(super) const SUCCESS: Code = 0;
pub(super) const OUT_OF_SPACE: Code = -3;
pub(super) const NO_VALUE: Code = -4;

macro_rules! handles {
    ($($name:ident),+ $(,)?) => {
        $(
            #[repr(C)]
            pub(super) struct $name {
                _private: [u8; 0],
            }
        )+
    };
}

handles!(
    Terminal,
    SnapshotDecoder,
    RenderState,
    RowIterator,
    RowCells,
    Formatter,
    KeyEncoder,
    KeyEvent,
    MouseEncoder,
    MouseEvent,
    Gesture,
    GestureEvent,
);

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct Bytes {
    pub(super) ptr: *const u8,
    pub(super) len: usize,
}

impl Bytes {
    pub(super) const EMPTY: Bytes = Bytes {
        ptr: ptr::null(),
        len: 0,
    };

    pub(super) fn of(bytes: &[u8]) -> Bytes {
        Bytes {
            ptr: bytes.as_ptr(),
            len: bytes.len(),
        }
    }
}

#[repr(C)]
pub(super) struct Buffer {
    pub(super) ptr: *mut u8,
    pub(super) capacity: usize,
    pub(super) len: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(super) struct Color {
    pub(super) red: u8,
    pub(super) green: u8,
    pub(super) blue: u8,
}

#[repr(C)]
pub(super) struct ModeValue {
    pub(super) mode: u16,
    pub(super) value: bool,
}

#[repr(C)]
#[derive(Default)]
pub(super) struct Scrollbar {
    pub(super) total: u64,
    pub(super) offset: u64,
    pub(super) len: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct ScrollViewport {
    pub(super) tag: c_int,
    pub(super) value: ScrollValue,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) union ScrollValue {
    pub(super) delta: isize,
    pub(super) padding: [u64; 2],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct Coordinate {
    pub(super) column: u16,
    pub(super) row: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) union PointValue {
    pub(super) coordinate: Coordinate,
    pub(super) padding: [u64; 2],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct Point {
    pub(super) tag: c_int,
    pub(super) value: PointValue,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct GridRef {
    pub(super) node: *mut c_void,
    pub(super) column: u16,
    pub(super) row: u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct Selection {
    pub(super) start: GridRef,
    pub(super) end: GridRef,
    pub(super) rectangle: bool,
}

#[repr(C)]
pub(super) struct GestureBehaviors {
    pub(super) single_click: c_int,
    pub(super) double_click: c_int,
    pub(super) triple_click: c_int,
}

#[repr(C)]
pub(super) struct GestureGeometry {
    pub(super) columns: u32,
    pub(super) cell_width: u32,
    pub(super) padding_left: u32,
    pub(super) screen_height: u32,
}

#[repr(C)]
pub(super) struct SurfacePosition {
    pub(super) x: f64,
    pub(super) y: f64,
}

#[repr(C)]
pub(super) struct RowSelection {
    pub(super) size: usize,
    pub(super) start: u16,
    pub(super) end: u16,
}

#[repr(C)]
pub(super) struct RenderCursor {
    pub(super) size: usize,
    pub(super) in_viewport: bool,
    pub(super) column: u16,
    pub(super) row: u16,
    pub(super) wide_tail: bool,
    pub(super) visible: bool,
    pub(super) blinking: bool,
    pub(super) password_input: bool,
    pub(super) shape: c_int,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(super) struct StyleColor {
    pub(super) tag: u8,
    pub(super) value: Color,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(super) struct Style {
    pub(super) text: StyleColor,
    pub(super) background: StyleColor,
    pub(super) underline: StyleColor,
    pub(super) flags: u16,
    pub(super) reserved: u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct ReportedSize {
    pub(super) rows: u16,
    pub(super) columns: u16,
    pub(super) cell_width: u32,
    pub(super) cell_height: u32,
}

#[repr(C)]
pub(super) struct ClipboardContent {
    pub(super) mime: Bytes,
    pub(super) data: Bytes,
}

#[repr(C)]
pub(super) struct ClipboardReply {
    pub(super) size: usize,
    pub(super) result: c_int,
    pub(super) remember: bool,
}

#[repr(C)]
pub(super) struct ClipboardWrite {
    pub(super) location: c_int,
    pub(super) contents: *const ClipboardContent,
    pub(super) contents_len: usize,
    pub(super) name: Bytes,
    pub(super) granted: bool,
    pub(super) can_remember: bool,
    pub(super) context: *const c_void,
    pub(super) reply: Option<unsafe extern "C" fn(*const ClipboardWrite, *const ClipboardReply)>,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct Reader {
    pub(super) read: unsafe extern "C" fn(*mut c_void, *mut u8, usize, *mut usize) -> bool,
    pub(super) userdata: *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct Writer {
    pub(super) write: unsafe extern "C" fn(*mut c_void, *const u8, usize) -> bool,
    pub(super) userdata: *mut c_void,
}

#[repr(C)]
pub(super) struct MouseSize {
    pub(super) size: usize,
    pub(super) screen_width: u32,
    pub(super) screen_height: u32,
    pub(super) cell_width: u32,
    pub(super) cell_height: u32,
    pub(super) padding_top: u32,
    pub(super) padding_bottom: u32,
    pub(super) padding_right: u32,
    pub(super) padding_left: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct MousePosition {
    pub(super) x: f32,
    pub(super) y: f32,
}

pub(super) mod terminal_option {
    use super::c_int;
    pub(crate) const USERDATA: c_int = 1;
    pub(crate) const WRITE_PTY: c_int = 2;
    pub(crate) const XTVERSION: c_int = 5;
    pub(crate) const TITLE_CHANGED: c_int = 6;
    pub(crate) const SIZE: c_int = 7;
    pub(crate) const COLOR_SCHEME: c_int = 8;
    pub(crate) const TEXT_COLOR: c_int = 12;
    pub(crate) const BACKGROUND_COLOR: c_int = 13;
    pub(crate) const CURSOR_COLOR: c_int = 14;
    pub(crate) const PALETTE: c_int = 15;
    pub(crate) const IMAGE_STORAGE_LIMIT: c_int = 16;
    pub(crate) const SELECTION: c_int = 22;
    pub(crate) const CLIPBOARD_WRITE: c_int = 27;
    pub(crate) const SCROLLBACK_MAX_BYTES: c_int = 28;
    pub(crate) const SCROLLBACK_MAX_LINES: c_int = 29;
    pub(crate) const CONTINUATION_MAX_BYTES: c_int = 32;
    pub(crate) const TERMINFO_NAME: c_int = 38;
    pub(crate) const CLIPBOARD_WRITE_MAX_BYTES: c_int = 40;
}

pub(super) mod terminal_data {
    use super::c_int;
    pub(crate) const COLUMNS: c_int = 1;
    pub(crate) const ROWS: c_int = 2;
    pub(crate) const CURSOR_ROW: c_int = 4;
    pub(crate) const ACTIVE_SCREEN: c_int = 6;
    pub(crate) const KEYBOARD_FLAGS: c_int = 8;
    pub(crate) const SCROLLBAR: c_int = 9;
    pub(crate) const MOUSE_TRACKING: c_int = 11;
    pub(crate) const TITLE: c_int = 12;
    pub(crate) const WIDTH: c_int = 16;
    pub(crate) const HEIGHT: c_int = 17;
    pub(crate) const SELECTION: c_int = 31;
    pub(crate) const MODE: c_int = 37;
    pub(crate) const AT_GROUND: c_int = 38;
}

pub(super) const SCROLL_TOP: c_int = 0;
pub(super) const SCROLL_BOTTOM: c_int = 1;
pub(super) const SCROLL_DELTA: c_int = 2;
pub(super) const ALTERNATE_SCREEN: c_int = 1;
pub(super) const COMPRESS_FULL: c_int = 1;
pub(super) const POINT_VIEWPORT: c_int = 1;
pub(super) const POINT_SCREEN: c_int = 2;

pub(super) const MODE_FOCUS: u16 = 1004;
pub(super) const MODE_WHEEL_SENDS_ARROWS: u16 = 1007;
pub(super) const MODE_BRACKETED_PASTE: u16 = 2004;
pub(super) const MODE_DRAWS_IN_ONE_GO: u16 = 2026;
pub(super) const MODE_REPORT_COLOR_SCHEME: u16 = 2031;

pub(super) const LIGHT: c_int = 0;
pub(super) const DARK: c_int = 1;

pub(super) const CLIPBOARD_STANDARD: c_int = 0;
pub(super) const CLIPBOARD_SUCCESS: c_int = 0;
pub(super) const CLIPBOARD_DENIED: c_int = 1;

pub(super) mod decoder_option {
    use super::c_int;
    pub(crate) const MAX_CONTINUATION_BYTES: c_int = 1;
    pub(crate) const RETAIN_CONTINUATION: c_int = 2;
    pub(crate) const COMPRESS_HISTORY: c_int = 3;
    pub(crate) const IMAGE_STORAGE_LIMIT: c_int = 4;
}

pub(super) mod render_data {
    use super::c_int;
    pub(crate) const DIRTY: c_int = 3;
    pub(crate) const ROW_ITERATOR: c_int = 4;
    pub(crate) const BACKGROUND: c_int = 5;
    pub(crate) const TEXT: c_int = 6;
    pub(crate) const CURSOR_COLOR: c_int = 7;
    pub(crate) const CURSOR: c_int = 18;
    pub(crate) const CLEAN: c_int = 0;
    pub(crate) const ALL_CHANGED: c_int = 2;
}

pub(super) mod row_data {
    use super::c_int;
    pub(crate) const DIRTY: c_int = 1;
    pub(crate) const CELLS: c_int = 3;
    pub(crate) const SELECTION: c_int = 4;
}

pub(super) mod cell_data {
    use super::c_int;
    pub(crate) const RAW: c_int = 1;
    pub(crate) const STYLE: c_int = 2;
    pub(crate) const BACKGROUND: c_int = 5;
    pub(crate) const TEXT: c_int = 6;
    pub(crate) const HAS_STYLING: c_int = 8;
    pub(crate) const UTF8: c_int = 9;
}

pub(super) const ROW_WRAPS: c_int = 1;
pub(super) const CELL_WIDTH_KIND: c_int = 3;
pub(super) const NARROW: c_int = 0;
pub(super) const WIDE: c_int = 1;

pub(super) const CURSOR_BAR: c_int = 0;
pub(super) const CURSOR_UNDERLINE: c_int = 2;

pub(super) mod style_flag {
    pub(crate) const BOLD: u16 = 1;
    pub(crate) const ITALIC: u16 = 1 << 1;
    pub(crate) const FAINT: u16 = 1 << 2;
    pub(crate) const INVERSE: u16 = 1 << 4;
    pub(crate) const INVISIBLE: u16 = 1 << 5;
    pub(crate) const STRIKETHROUGH: u16 = 1 << 6;
    pub(crate) const UNDERLINE: u16 = 7 << 8;
}

pub(super) mod formatter_option {
    use super::c_int;
    pub(crate) const UNWRAP: c_int = 2;
    pub(crate) const SELECTION: c_int = 4;
}

pub(super) mod modifier {
    pub(crate) const SHIFT: u16 = 1;
    pub(crate) const CONTROL: u16 = 1 << 1;
    pub(crate) const ALT: u16 = 1 << 2;
}

pub(super) mod key {
    use super::c_int;
    pub(crate) const PRESS: c_int = 1;
    pub(crate) const REPEAT: c_int = 2;
    pub(crate) const UNIDENTIFIED: c_int = 0;
    pub(crate) const BACKQUOTE: c_int = 1;
    pub(crate) const BACKSLASH: c_int = 2;
    pub(crate) const BRACKET_LEFT: c_int = 3;
    pub(crate) const BRACKET_RIGHT: c_int = 4;
    pub(crate) const COMMA: c_int = 5;
    pub(crate) const DIGIT_0: c_int = 6;
    pub(crate) const EQUAL: c_int = 16;
    pub(crate) const A: c_int = 20;
    pub(crate) const MINUS: c_int = 46;
    pub(crate) const PERIOD: c_int = 47;
    pub(crate) const QUOTE: c_int = 48;
    pub(crate) const SEMICOLON: c_int = 49;
    pub(crate) const SLASH: c_int = 50;
    pub(crate) const BACKSPACE: c_int = 53;
    pub(crate) const ENTER: c_int = 58;
    pub(crate) const SPACE: c_int = 63;
    pub(crate) const TAB: c_int = 64;
    pub(crate) const DELETE: c_int = 68;
    pub(crate) const END: c_int = 69;
    pub(crate) const HOME: c_int = 71;
    pub(crate) const INSERT: c_int = 72;
    pub(crate) const PAGE_DOWN: c_int = 73;
    pub(crate) const PAGE_UP: c_int = 74;
    pub(crate) const DOWN: c_int = 75;
    pub(crate) const LEFT: c_int = 76;
    pub(crate) const RIGHT: c_int = 77;
    pub(crate) const UP: c_int = 78;
    pub(crate) const ESCAPE: c_int = 120;
    pub(crate) const F1: c_int = 121;
    pub(crate) const LAST_FUNCTION: u8 = 25;
}

pub(super) mod mouse {
    use super::c_int;
    pub(crate) const PRESS: c_int = 0;
    pub(crate) const RELEASE: c_int = 1;
    pub(crate) const MOTION: c_int = 2;
    pub(crate) const LEFT: c_int = 1;
    pub(crate) const RIGHT: c_int = 2;
    pub(crate) const MIDDLE: c_int = 3;
    pub(crate) const WHEEL_UP: c_int = 4;
    pub(crate) const WHEEL_DOWN: c_int = 5;
    pub(crate) const WHEEL_LEFT: c_int = 6;
    pub(crate) const WHEEL_RIGHT: c_int = 7;
    pub(crate) const OPTION_SIZE: c_int = 3;
    pub(crate) const OPTION_BUTTON_HELD: c_int = 4;
    pub(crate) const OPTION_TRACK_LAST_CELL: c_int = 5;
}

pub(super) mod gesture {
    use super::c_int;
    pub(crate) const PRESS: c_int = 0;
    pub(crate) const DRAG: c_int = 2;
    pub(crate) const BY_CELL: c_int = 0;
    pub(crate) const BY_WORD: c_int = 1;
    pub(crate) const BY_LINE: c_int = 2;
    pub(crate) const OPTION_REF: c_int = 1;
    pub(crate) const OPTION_POSITION: c_int = 2;
    pub(crate) const OPTION_BEHAVIORS: c_int = 7;
    pub(crate) const OPTION_GEOMETRY: c_int = 9;
}

pub(super) const FOCUS_GAINED: c_int = 0;
pub(super) const FOCUS_LOST: c_int = 1;

unsafe extern "C" {
    pub(super) fn ghostty_version() -> *const c_char;
    pub(super) fn ghostty_unicode_codepoint_width(codepoint: u32) -> u8;
    #[cfg(test)]
    pub(super) fn ghostty_type_json() -> *const c_char;

    pub(super) fn ghostty_terminal_new(
        allocator: *const c_void,
        terminal: *mut *mut Terminal,
        columns: u16,
        rows: u16,
    ) -> Code;
    pub(super) fn ghostty_terminal_free(terminal: *mut Terminal);
    pub(super) fn ghostty_terminal_resize(
        terminal: *mut Terminal,
        columns: u16,
        rows: u16,
        cell_width: u32,
        cell_height: u32,
    ) -> Code;
    pub(super) fn ghostty_terminal_set(
        terminal: *mut Terminal,
        option: c_int,
        value: *const c_void,
    ) -> Code;
    pub(super) fn ghostty_terminal_get(
        terminal: *mut Terminal,
        data: c_int,
        out: *mut c_void,
    ) -> Code;
    pub(super) fn ghostty_terminal_vt_write(terminal: *mut Terminal, data: *const u8, len: usize);
    pub(super) fn ghostty_terminal_scroll_viewport(
        terminal: *mut Terminal,
        by: ScrollViewport,
    ) -> Code;
    pub(super) fn ghostty_terminal_compress(
        terminal: *mut Terminal,
        mode: c_int,
        result: *mut c_int,
    ) -> Code;
    pub(super) fn ghostty_terminal_grid_ref(
        terminal: *mut Terminal,
        point: Point,
        out: *mut GridRef,
    ) -> Code;
    pub(super) fn ghostty_grid_ref_hyperlink_uri(
        at: *const GridRef,
        buffer: *mut u8,
        len: usize,
        written: *mut usize,
    ) -> Code;
    pub(super) fn ghostty_grid_ref_graphemes(
        at: *const GridRef,
        buffer: *mut u32,
        len: usize,
        written: *mut usize,
    ) -> Code;
    pub(super) fn ghostty_grid_ref_cell(at: *const GridRef, out: *mut u64) -> Code;
    pub(super) fn ghostty_grid_ref_row(at: *const GridRef, out: *mut u64) -> Code;
    pub(super) fn ghostty_row_get(row: u64, data: c_int, out: *mut c_void) -> Code;

    pub(super) fn ghostty_snapshot_encode(terminal: *mut Terminal, writer: Writer) -> Code;
    pub(super) fn ghostty_snapshot_decoder_new(
        allocator: *const c_void,
        decoder: *mut *mut SnapshotDecoder,
        reader: Reader,
    ) -> Code;
    pub(super) fn ghostty_snapshot_decoder_free(decoder: *mut SnapshotDecoder);
    pub(super) fn ghostty_snapshot_decoder_set(
        decoder: *mut SnapshotDecoder,
        option: c_int,
        value: *const c_void,
    ) -> Code;
    pub(super) fn ghostty_snapshot_decoder_ready(
        decoder: *mut SnapshotDecoder,
        terminal: *mut *mut Terminal,
    ) -> Code;
    pub(super) fn ghostty_snapshot_decoder_next(decoder: *mut SnapshotDecoder) -> Code;

    pub(super) fn ghostty_render_state_new(
        allocator: *const c_void,
        state: *mut *mut RenderState,
    ) -> Code;
    pub(super) fn ghostty_render_state_free(state: *mut RenderState);
    pub(super) fn ghostty_render_state_update(
        state: *mut RenderState,
        terminal: *mut Terminal,
    ) -> Code;
    pub(super) fn ghostty_render_state_clean(state: *mut RenderState) -> Code;
    pub(super) fn ghostty_render_state_get(
        state: *mut RenderState,
        data: c_int,
        out: *mut c_void,
    ) -> Code;
    pub(super) fn ghostty_render_state_row_iterator_new(
        allocator: *const c_void,
        rows: *mut *mut RowIterator,
    ) -> Code;
    pub(super) fn ghostty_render_state_row_iterator_free(rows: *mut RowIterator);
    pub(super) fn ghostty_render_state_row_iterator_next(rows: *mut RowIterator) -> bool;
    pub(super) fn ghostty_render_state_row_get(
        rows: *mut RowIterator,
        data: c_int,
        out: *mut c_void,
    ) -> Code;
    pub(super) fn ghostty_render_state_row_cells_new(
        allocator: *const c_void,
        cells: *mut *mut RowCells,
    ) -> Code;
    pub(super) fn ghostty_render_state_row_cells_free(cells: *mut RowCells);
    pub(super) fn ghostty_render_state_row_cells_next(cells: *mut RowCells) -> bool;
    pub(super) fn ghostty_render_state_row_cells_get(
        cells: *mut RowCells,
        data: c_int,
        out: *mut c_void,
    ) -> Code;
    pub(super) fn ghostty_cell_get(cell: u64, data: c_int, out: *mut c_void) -> Code;

    pub(super) fn ghostty_formatter_terminal_new(
        allocator: *const c_void,
        formatter: *mut *mut Formatter,
        terminal: *mut Terminal,
    ) -> Code;
    pub(super) fn ghostty_formatter_free(formatter: *mut Formatter);
    pub(super) fn ghostty_formatter_set(
        formatter: *mut Formatter,
        option: c_int,
        value: *const c_void,
    ) -> Code;
    pub(super) fn ghostty_formatter_format(formatter: *mut Formatter, writer: Writer) -> Code;

    pub(super) fn ghostty_color_palette_default(out: *mut Color);
    pub(super) fn ghostty_color_scheme_report_encode(
        scheme: c_int,
        buffer: *mut u8,
        len: usize,
        written: *mut usize,
    ) -> Code;

    pub(super) fn ghostty_key_encoder_new(
        allocator: *const c_void,
        encoder: *mut *mut KeyEncoder,
    ) -> Code;
    pub(super) fn ghostty_key_encoder_free(encoder: *mut KeyEncoder);
    pub(super) fn ghostty_key_encoder_set_from_terminal(
        encoder: *mut KeyEncoder,
        terminal: *mut Terminal,
    ) -> Code;
    pub(super) fn ghostty_key_encoder_encode(
        encoder: *mut KeyEncoder,
        event: *mut KeyEvent,
        buffer: *mut u8,
        len: usize,
        written: *mut usize,
    ) -> Code;
    pub(super) fn ghostty_key_event_new(
        allocator: *const c_void,
        event: *mut *mut KeyEvent,
    ) -> Code;
    pub(super) fn ghostty_key_event_free(event: *mut KeyEvent);
    pub(super) fn ghostty_key_event_set_action(event: *mut KeyEvent, action: c_int) -> Code;
    pub(super) fn ghostty_key_event_set_key(event: *mut KeyEvent, key: c_int) -> Code;
    pub(super) fn ghostty_key_event_set_mods(event: *mut KeyEvent, modifiers: u16) -> Code;
    pub(super) fn ghostty_key_event_set_consumed_mods(event: *mut KeyEvent, modifiers: u16)
    -> Code;
    pub(super) fn ghostty_key_event_set_utf8(event: *mut KeyEvent, text: Bytes) -> Code;
    pub(super) fn ghostty_key_event_set_unshifted_codepoint(
        event: *mut KeyEvent,
        codepoint: u32,
    ) -> Code;

    pub(super) fn ghostty_mouse_encoder_new(
        allocator: *const c_void,
        encoder: *mut *mut MouseEncoder,
    ) -> Code;
    pub(super) fn ghostty_mouse_encoder_free(encoder: *mut MouseEncoder);
    pub(super) fn ghostty_mouse_encoder_set(
        encoder: *mut MouseEncoder,
        option: c_int,
        value: *const c_void,
    ) -> Code;
    pub(super) fn ghostty_mouse_encoder_set_from_terminal(
        encoder: *mut MouseEncoder,
        terminal: *mut Terminal,
    ) -> Code;
    pub(super) fn ghostty_mouse_encoder_encode(
        encoder: *mut MouseEncoder,
        event: *mut MouseEvent,
        buffer: *mut u8,
        len: usize,
        written: *mut usize,
    ) -> Code;
    pub(super) fn ghostty_mouse_event_new(
        allocator: *const c_void,
        event: *mut *mut MouseEvent,
    ) -> Code;
    pub(super) fn ghostty_mouse_event_free(event: *mut MouseEvent);
    pub(super) fn ghostty_mouse_event_set_action(event: *mut MouseEvent, action: c_int) -> Code;
    pub(super) fn ghostty_mouse_event_set_button(event: *mut MouseEvent, button: c_int) -> Code;
    pub(super) fn ghostty_mouse_event_clear_button(event: *mut MouseEvent) -> Code;
    pub(super) fn ghostty_mouse_event_set_mods(event: *mut MouseEvent, modifiers: u16) -> Code;
    pub(super) fn ghostty_mouse_event_set_position(
        event: *mut MouseEvent,
        position: MousePosition,
    ) -> Code;

    pub(super) fn ghostty_paste_is_safe(text: *const c_char, len: usize) -> bool;
    pub(super) fn ghostty_paste_encode(
        text: *mut c_char,
        text_len: usize,
        bracketed: bool,
        buffer: *mut u8,
        len: usize,
        written: *mut usize,
    ) -> Code;
    pub(super) fn ghostty_focus_encode(
        event: c_int,
        buffer: *mut u8,
        len: usize,
        written: *mut usize,
    ) -> Code;

    pub(super) fn ghostty_selection_gesture_new(
        allocator: *const c_void,
        gesture: *mut *mut Gesture,
    ) -> Code;
    pub(super) fn ghostty_selection_gesture_free(gesture: *mut Gesture, terminal: *mut Terminal);
    pub(super) fn ghostty_selection_gesture_reset(gesture: *mut Gesture, terminal: *mut Terminal);
    pub(super) fn ghostty_selection_gesture_event_new(
        allocator: *const c_void,
        event: *mut *mut GestureEvent,
        kind: c_int,
    ) -> Code;
    pub(super) fn ghostty_selection_gesture_event_free(event: *mut GestureEvent);
    pub(super) fn ghostty_selection_gesture_event_set(
        event: *mut GestureEvent,
        option: c_int,
        value: *const c_void,
    ) -> Code;
    pub(super) fn ghostty_selection_gesture_event(
        gesture: *mut Gesture,
        terminal: *mut Terminal,
        event: *mut GestureEvent,
        out: *mut Selection,
    ) -> Code;
}
