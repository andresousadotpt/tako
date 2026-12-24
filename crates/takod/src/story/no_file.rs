use std::cmp::Reverse;

use tako_protocol::worktree::ChangedFile;

use super::shown_last::{is_lockfile, is_test};
use super::{Change, Group, Order};

pub fn order(change: &Change) -> Order {
    let (last, first): (Vec<&ChangedFile>, Vec<&ChangedFile>) = change
        .files
        .iter()
        .partition(|file| goes_last(change, &file.path));
    let mut main = used_by_others(change, &first);
    if main.is_empty() {
        let candidates = if first.is_empty() { &last } else { &first };
        main.extend(most_changed(candidates));
    }
    let side_effects = by_folder(first).into_iter().chain(by_folder(last));
    Order {
        side_effects: side_effects
            .filter(|file| !main.contains(file))
            .map(|file| Group::of_one(&file.path))
            .collect(),
        main: main.into_iter().map(|file| file.path.clone()).collect(),
    }
}

fn used_by_others<'a>(change: &Change, files: &[&'a ChangedFile]) -> Vec<&'a ChangedFile> {
    let users = |file: &ChangedFile| change.users.get(&file.path).copied();
    let mut used: Vec<&ChangedFile> = files
        .iter()
        .copied()
        .filter(|file| users(file).is_some())
        .collect();
    used.sort_by_key(|file| (Reverse(users(file)), most_changed_first(file)));
    used
}

fn goes_last(change: &Change, path: &str) -> bool {
    is_test(path) || is_lockfile(path) || change.generated.contains(path)
}

fn most_changed<'a>(files: &[&'a ChangedFile]) -> Option<&'a ChangedFile> {
    files
        .iter()
        .copied()
        .min_by_key(|file| most_changed_first(file))
}

fn most_changed_first(file: &ChangedFile) -> (Reverse<u64>, &str) {
    (Reverse(changed_lines(file)), &file.path)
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
        order_with_users(files, generated, &[])
    }

    fn order_with_users(
        files: Vec<ChangedFile>,
        generated: &[&str],
        users: &[(&str, usize)],
    ) -> (String, String) {
        let users = users.iter().map(|(path, users)| (path.to_string(), *users));
        let order = order(&Change {
            files,
            generated: generated.iter().map(|path| path.to_string()).collect(),
            users: users.collect(),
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

    #[test]
    fn the_files_that_others_use_are_the_main_change_most_used_first() {
        let files = vec![
            with_lines("a.rs", 90, 0),
            with_lines("b.rs", 1, 0),
            with_lines("c.rs", 2, 0),
            with_lines("d.rs", 3, 0),
            with_lines("e.rs", 2, 0),
        ];
        let users = [("b.rs", 2), ("c.rs", 1), ("d.rs", 1), ("e.rs", 1)];
        assert_eq!(
            order_with_users(files, &[], &users),
            placed("b.rs d.rs c.rs e.rs", "a.rs")
        );
    }

    #[test]
    fn a_file_that_goes_last_stays_there_when_others_use_it() {
        let files = vec![
            with_lines("src/api.pb.rs", 5, 0),
            with_lines("src/client.rs", 1, 0),
            with_lines("src/index.rs", 9, 0),
            with_lines("tests/setup.rs", 5, 0),
        ];
        let generated = ["src/api.pb.rs"];
        let mut users = vec![("src/api.pb.rs", 7), ("tests/setup.rs", 8)];
        assert_eq!(
            order_with_users(files.clone(), &generated, &users),
            placed("src/index.rs", "src/client.rs src/api.pb.rs tests/setup.rs")
        );
        users.push(("src/client.rs", 1));
        assert_eq!(
            order_with_users(files, &generated, &users),
            placed("src/client.rs", "src/index.rs src/api.pb.rs tests/setup.rs")
        );
    }
}
