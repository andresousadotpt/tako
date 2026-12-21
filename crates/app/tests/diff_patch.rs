use gpui_component::diff::{DiffFile, DiffFileStatus, DiffSide};
use takod::diff::{Version, compare};

fn version<'a>(path: &'a str, text: &'a str) -> Option<Version<'a>> {
    Some(Version {
        path,
        mode: "100644",
        text,
    })
}

fn parsed(old: Option<Version>, new: Option<Version>) -> DiffFile {
    let patch = compare(old, new).patch;
    let mut files = DiffFile::parse(&patch).unwrap_or_else(|error| panic!("{error}\n{patch}"));
    assert_eq!(files.len(), 1, "{patch}");
    files.remove(0)
}

fn paths(file: &DiffFile) -> (Option<&str>, Option<&str>) {
    (
        file.original_path().map(|path| path.as_ref()),
        file.modified_path().map(|path| path.as_ref()),
    )
}

fn lines(file: &DiffFile, side: DiffSide) -> Vec<&str> {
    file.source_lines()
        .filter(|(position, _)| position.side() == side)
        .map(|(_, text)| text.as_ref())
        .collect()
}

#[test]
fn the_view_reads_every_kind_of_change() {
    let text = "one\ntwo\n";
    let added = parsed(None, version("a b.txt", text));
    assert_eq!(added.status(), DiffFileStatus::Added);
    assert_eq!(paths(&added), (None, Some("a b.txt")));
    let deleted = parsed(version("a.txt", text), None);
    assert_eq!(deleted.status(), DiffFileStatus::Deleted);
    let renamed = parsed(
        version("a.txt", text),
        version("two\nlines \"é\".txt", text),
    );
    assert_eq!(renamed.status(), DiffFileStatus::Renamed);
    assert_eq!(
        paths(&renamed),
        (Some("a.txt"), Some("two\nlines \"é\".txt"))
    );
    let empty = parsed(None, version("empty.txt", ""));
    assert_eq!(empty.status(), DiffFileStatus::Added);
}

#[test]
fn the_view_reads_line_ends_and_unicode() {
    let old = "one\r\ncafé\r\nthree";
    let new = "one\r\ncafe\u{301} 👩‍🚀\r\nthree\n";
    let file = parsed(version("a.txt", old), version("a.txt", new));
    assert_eq!(file.status(), DiffFileStatus::Modified);
    assert_eq!(lines(&file, DiffSide::Original), ["café", "three"]);
    assert_eq!(
        lines(&file, DiffSide::Modified),
        ["one", "cafe\u{301} 👩‍🚀", "three"]
    );
}
