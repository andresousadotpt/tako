use std::path::PathBuf;

use tako_protocol::language_server::{EditBase, FileEdits, SpanEdit, TextPlace, TextSpan};

pub fn places_of(name: &str, text: &str) -> Vec<TextSpan> {
    let lines = text.lines().zip(0..);
    let places = lines.flat_map(|(line, row)| {
        let starts = line.match_indices(name).map(|(start, _)| start as u32);
        let place = move |column| TextPlace { line: row, column };
        starts.map(move |start| TextSpan {
            start: place(start),
            end: place(start + name.len() as u32),
        })
    });
    places.collect()
}

pub fn rename_in(path: PathBuf, base: EditBase, [old, new]: [&str; 2], text: &str) -> FileEdits {
    let edits = places_of(old, text).into_iter().map(|span| SpanEdit {
        span,
        text: new.to_string(),
    });
    FileEdits {
        path,
        base,
        rename_from: None,
        edits: edits.collect(),
    }
}
