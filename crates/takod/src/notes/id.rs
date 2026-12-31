use tako_protocol::note::NoteId;

use super::NOTES;

const EXTENSION: &str = ".md";

pub fn of(path_in_home: &str) -> NoteId {
    let name = path_in_home
        .strip_prefix(NOTES)
        .and_then(|rest| rest.strip_prefix('/'))
        .unwrap_or(path_in_home);
    NoteId(name.strip_suffix(EXTENSION).unwrap_or(name).to_string())
}

pub fn path_in_home(note: &NoteId) -> Option<String> {
    let is_a_name = |part: &str| !part.is_empty() && !part.starts_with('.');
    let is_inside = !note.0.contains('\0') && note.0.split('/').all(is_a_name);
    is_inside.then(|| format!("{NOTES}/{}{EXTENSION}", note.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(id: &str) -> Option<String> {
        path_in_home(&NoteId(id.to_string()))
    }

    #[test]
    fn an_id_is_the_path_with_no_extension() {
        for (id, expected) in [
            ("2026-12-28-keys", "notes/2026-12-28-keys.md"),
            ("work/api v1.2", "notes/work/api v1.2.md"),
        ] {
            assert_eq!(path(id).as_deref(), Some(expected));
            assert_eq!(of(expected).0, id);
        }
    }

    #[test]
    fn an_id_never_leaves_your_notes() {
        for id in [
            "",
            "..",
            "../settings",
            "work/../../settings",
            "/etc/hosts",
            "./keys",
            ".trash/2026-12-29/keys",
            "work/.draft",
            "work//keys",
            "work/",
            "keys\0",
        ] {
            assert_eq!(path(id), None, "{id:?}");
        }
    }
}
