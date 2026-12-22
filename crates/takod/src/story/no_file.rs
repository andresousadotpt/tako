use std::cmp::Reverse;

use tako_protocol::worktree::ChangedFile;

use super::shown_last::{is_lockfile, is_test};
use super::{Change, Group, Order};

pub fn order(change: &Change) -> Order {
    let (last, first): (Vec<&ChangedFile>, Vec<&ChangedFile>) = change
        .files
        .iter()
        .partition(|file| goes_last(change, &file.path));
    let candidates = if first.is_empty() { &last } else { &first };
    let Some(main) = most_changed(candidates) else {
        return Order::default();
    };
    let side_effects = by_folder(first).into_iter().chain(by_folder(last));
    Order {
        main: vec![main.path.clone()],
        side_effects: side_effects
            .filter(|file| file.path != main.path)
            .map(|file| Group::of_one(&file.path))
            .collect(),
    }
}

fn goes_last(change: &Change, path: &str) -> bool {
    is_test(path) || is_lockfile(path) || change.generated.contains(path)
}

fn most_changed<'a>(files: &[&'a ChangedFile]) -> Option<&'a ChangedFile> {
    files
        .iter()
        .min_by_key(|file| (Reverse(changed_lines(file)), &file.path))
        .copied()
}

fn changed_lines(file: &ChangedFile) -> u64 {
    u64::from(file.added) + u64::from(file.removed)
}

fn by_folder(mut files: Vec<&ChangedFile>) -> Vec<&ChangedFile> {
    files.sort_by_key(|file| file.path.rsplit_once('/').unwrap_or(("", &file.path)));
    files
}

#[cfg(test)]
mod tests {
    use super::super::samples::{change, changed};
    use super::*;

    fn with_lines(path: &str, added: u32, removed: u32) -> ChangedFile {
        ChangedFile {
            added,
            removed,
            ..changed(path)
        }
    }

    fn order_of(files: Vec<ChangedFile>, generated: &[&str]) -> (String, String) {
        let order = order(&Change {
            files,
            generated: generated.iter().map(|path| path.to_string()).collect(),
            ..change("api", &[])
        });
        let side_effects: Vec<String> = order
            .side_effects
            .iter()
            .map(|group| group.paths.join(" "))
            .collect();
        (order.main.join(" "), side_effects.join(" "))
    }

    fn placed(main: &str, side_effects: &str) -> (String, String) {
        (main.to_string(), side_effects.to_string())
    }

    #[test]
    fn the_file_with_the_most_changed_lines_is_the_main_change() {
        let files = vec![
            with_lines("a.rs", 8, 1),
            with_lines("b.rs", 4, 6),
            with_lines("c.rs", 2, 0),
        ];
        assert_eq!(order_of(files, &[]), placed("b.rs", "a.rs c.rs"));
    }

    #[test]
    fn the_first_name_wins_when_two_files_changed_as_much() {
        let files = vec![with_lines("b.rs", 5, 0), with_lines("a.rs", 0, 5)];
        assert_eq!(order_of(files, &[]), placed("a.rs", "b.rs"));
    }

    #[test]
    fn tests_lockfiles_and_generated_files_go_last() {
        let files = vec![
            with_lines("Cargo.lock", 900, 0),
            with_lines("src/api.pb.rs", 500, 0),
            with_lines("src/client.rs", 9, 0),
            with_lines("src/index.rs", 1, 0),
            with_lines("tests/client.rs", 80, 0),
        ];
        assert_eq!(
            order_of(files, &["src/api.pb.rs"]),
            placed(
                "src/client.rs",
                "src/index.rs Cargo.lock src/api.pb.rs tests/client.rs"
            )
        );
    }

    #[test]
    fn the_other_files_go_by_folder() {
        let files = vec![
            with_lines("src/a/z.rs", 1, 0),
            with_lines("src/b.rs", 1, 0),
            with_lines("src/main.rs", 9, 0),
            with_lines("zoo.md", 1, 0),
        ];
        assert_eq!(
            order_of(files, &[]),
            placed("src/main.rs", "zoo.md src/b.rs src/a/z.rs")
        );
    }

    #[test]
    fn with_only_files_that_go_last_the_most_changed_one_is_the_main_change() {
        let files = vec![
            with_lines("Cargo.lock", 3, 0),
            with_lines("tests/client.rs", 40, 0),
        ];
        assert_eq!(
            order_of(files, &[]),
            placed("tests/client.rs", "Cargo.lock")
        );
    }

    #[test]
    fn no_file_gives_no_order() {
        assert_eq!(order_of(Vec::new(), &[]), placed("", ""));
    }
}
