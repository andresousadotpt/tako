use std::ffi::CStr;
use std::mem::{align_of, offset_of, size_of};

use serde_json::Value;

use super::sys;

fn library_types() -> Value {
    let json = unsafe { CStr::from_ptr(sys::ghostty_type_json()) };
    let list: Value = serde_json::from_slice(json.to_bytes()).unwrap();
    list["types"].clone()
}

fn assert_layout(types: &Value, name: &str, size: usize, align: usize, offsets: &[(&str, usize)]) {
    let library = &types[name];
    assert_eq!(library["size"], size, "size of {name}");
    assert_eq!(library["align"], align, "align of {name}");
    let fields = library["fields"].as_object().unwrap();
    assert_eq!(fields.len(), offsets.len(), "fields of {name}");
    for (field, offset) in offsets {
        assert_eq!(fields[*field]["offset"], *offset, "{name}.{field}");
    }
}

macro_rules! assert_same_layout {
    ($types:expr, $name:literal, $ours:ty, { $($field:literal: $our_field:ident),+ $(,)? }) => {
        assert_layout(
            $types,
            $name,
            size_of::<$ours>(),
            align_of::<$ours>(),
            &[$(($field, offset_of!($ours, $our_field))),+],
        )
    };
}

#[test]
fn each_struct_has_the_layout_of_the_library() {
    let types = &library_types();
    assert_same_layout!(types, "GhosttyString", sys::Bytes, { "ptr": ptr, "len": len });
    assert_same_layout!(types, "GhosttyBuffer", sys::Buffer, {
        "ptr": ptr, "cap": capacity, "len": len,
    });
    assert_same_layout!(types, "GhosttyColorRgb", sys::Color, {
        "r": red, "g": green, "b": blue,
    });
    assert_same_layout!(types, "GhosttyTerminalModeConfig", sys::ModeValue, {
        "mode": mode, "value": value,
    });
    assert_same_layout!(types, "GhosttyTerminalScrollbar", sys::Scrollbar, {
        "total": total, "offset": offset, "len": len,
    });
    assert_same_layout!(types, "GhosttyTerminalScrollViewport", sys::ScrollViewport, {
        "tag": tag, "value": value,
    });
    assert_same_layout!(types, "GhosttyPointCoordinate", sys::Coordinate, {
        "x": column, "y": row,
    });
    assert_same_layout!(types, "GhosttyPoint", sys::Point, { "tag": tag, "value": value });
    assert_same_layout!(types, "GhosttyGridRef", sys::GridRef, {
        "node": node, "x": column, "y": row,
    });
    assert_same_layout!(types, "GhosttySelection", sys::Selection, {
        "start": start, "end": end, "rectangle": rectangle,
    });
    assert_same_layout!(types, "GhosttyTerminalSelectWordOptions", sys::SelectWord, {
        "size": size, "ref": at, "boundary_codepoints": boundaries,
        "boundary_codepoints_len": boundaries_len,
    });
    assert_same_layout!(types, "GhosttySelectionGestureBehaviors", sys::GestureBehaviors, {
        "single_click": single_click, "double_click": double_click, "triple_click": triple_click,
    });
    assert_same_layout!(types, "GhosttySelectionGestureGeometry", sys::GestureGeometry, {
        "columns": columns, "cell_width": cell_width, "padding_left": padding_left,
        "screen_height": screen_height,
    });
    assert_same_layout!(types, "GhosttySurfacePosition", sys::SurfacePosition, {
        "x": x, "y": y,
    });
}

#[test]
fn each_screen_struct_has_the_layout_of_the_library() {
    let types = &library_types();
    assert_same_layout!(types, "GhosttyRenderStateRowSelection", sys::RowSelection, {
        "size": size, "start_x": start, "end_x": end,
    });
    assert_same_layout!(types, "GhosttyRenderStateCursor", sys::RenderCursor, {
        "size": size, "viewport_has_value": in_viewport, "viewport_x": column, "viewport_y": row,
        "wide_tail": wide_tail, "visible": visible, "blinking": blinking,
        "password_input": password_input, "visual_style": shape,
    });
    assert_same_layout!(types, "GhosttyStyleColor", sys::StyleColor, {
        "tag": tag, "value": value,
    });
    assert_same_layout!(types, "GhosttyStyle", sys::Style, {
        "fg_color": text, "bg_color": background, "underline_color": underline,
        "flags": flags, "reserved": reserved,
    });
}

#[test]
fn each_struct_of_a_callback_has_the_layout_of_the_library() {
    let types = &library_types();
    assert_same_layout!(types, "GhosttySizeReportSize", sys::ReportedSize, {
        "rows": rows, "columns": columns, "cell_width": cell_width, "cell_height": cell_height,
    });
    assert_same_layout!(types, "GhosttyClipboardContent", sys::ClipboardContent, {
        "mime": mime, "data": data,
    });
    assert_same_layout!(types, "GhosttyClipboardWriteReply", sys::ClipboardReply, {
        "size": size, "result": result, "remember": remember,
    });
    assert_same_layout!(types, "GhosttyClipboardWrite", sys::ClipboardWrite, {
        "location": location, "contents": contents, "contents_len": contents_len, "name": name,
        "granted": granted, "can_remember": can_remember, "ctx": context, "reply": reply,
    });
    assert_same_layout!(types, "GhosttyReader", sys::Reader, {
        "read": read, "userdata": userdata,
    });
    assert_same_layout!(types, "GhosttyWriter", sys::Writer, {
        "write": write, "userdata": userdata,
    });
    assert_same_layout!(types, "GhosttyMouseEncoderSize", sys::MouseSize, {
        "size": size, "screen_width": screen_width, "screen_height": screen_height,
        "cell_width": cell_width, "cell_height": cell_height, "padding_top": padding_top,
        "padding_bottom": padding_bottom, "padding_right": padding_right,
        "padding_left": padding_left,
    });
    assert_same_layout!(types, "GhosttyMousePosition", sys::MousePosition, { "x": x, "y": y });
}

fn assert_value(types: &Value, name: &str, value: &str, ours: i64) {
    assert_eq!(types[name]["values"][value], ours, "{name} {value}");
}

#[test]
fn each_number_means_the_same_in_the_library() {
    let types = &library_types();
    for (value, ours) in [
        ("USERDATA", sys::terminal_option::USERDATA),
        ("WRITE_PTY", sys::terminal_option::WRITE_PTY),
        ("XTVERSION", sys::terminal_option::XTVERSION),
        ("TITLE_CHANGED", sys::terminal_option::TITLE_CHANGED),
        ("SIZE", sys::terminal_option::SIZE),
        ("COLOR_SCHEME", sys::terminal_option::COLOR_SCHEME),
        ("COLOR_FOREGROUND", sys::terminal_option::TEXT_COLOR),
        ("COLOR_BACKGROUND", sys::terminal_option::BACKGROUND_COLOR),
        ("COLOR_CURSOR", sys::terminal_option::CURSOR_COLOR),
        ("COLOR_PALETTE", sys::terminal_option::PALETTE),
        (
            "KITTY_IMAGE_STORAGE_LIMIT",
            sys::terminal_option::IMAGE_STORAGE_LIMIT,
        ),
        ("SELECTION", sys::terminal_option::SELECTION),
        ("CLIPBOARD_WRITE", sys::terminal_option::CLIPBOARD_WRITE),
        (
            "SCROLLBACK_MAX_BYTES",
            sys::terminal_option::SCROLLBACK_MAX_BYTES,
        ),
        (
            "SCROLLBACK_MAX_LINES",
            sys::terminal_option::SCROLLBACK_MAX_LINES,
        ),
        (
            "CONTINUATION_MAX_BYTES",
            sys::terminal_option::CONTINUATION_MAX_BYTES,
        ),
        ("TERMINFO_NAME", sys::terminal_option::TERMINFO_NAME),
        (
            "CLIPBOARD_WRITE_MAX_BYTES",
            sys::terminal_option::CLIPBOARD_WRITE_MAX_BYTES,
        ),
    ] {
        assert_value(types, "GhosttyTerminalOption", value, i64::from(ours));
    }
    for (value, ours) in [
        ("COLS", sys::terminal_data::COLUMNS),
        ("ROWS", sys::terminal_data::ROWS),
        ("CURSOR_Y", sys::terminal_data::CURSOR_ROW),
        ("ACTIVE_SCREEN", sys::terminal_data::ACTIVE_SCREEN),
        ("KITTY_KEYBOARD_FLAGS", sys::terminal_data::KEYBOARD_FLAGS),
        ("SCROLLBAR", sys::terminal_data::SCROLLBAR),
        ("MOUSE_TRACKING", sys::terminal_data::MOUSE_TRACKING),
        ("TITLE", sys::terminal_data::TITLE),
        ("WIDTH_PX", sys::terminal_data::WIDTH),
        ("HEIGHT_PX", sys::terminal_data::HEIGHT),
        ("SELECTION", sys::terminal_data::SELECTION),
        ("MODE", sys::terminal_data::MODE),
        ("VT_GROUND", sys::terminal_data::AT_GROUND),
    ] {
        assert_value(types, "GhosttyTerminalData", value, i64::from(ours));
    }
}
