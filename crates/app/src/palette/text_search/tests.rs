use std::fs;
use std::time::Duration;

use super::*;

fn search(text: &str) -> Search {
    Search {
        session: SessionId("api".to_string()),
        query: TextQuery {
            text: text.to_string(),
            ..TextQuery::default()
        },
        most: 3,
    }
}

fn started(id: u64) -> Started {
    Started {
        search: TextSearchId(id),
        yours: YourLines::new(),
    }
}

fn line(number: u32) -> LineWithText {
    let at = TextPlace {
        line: number,
        column: 0,
    };
    LineWithText::new(at, "retry".to_string(), std::iter::once(0..5))
}

fn found(id: u64, files: &[(&str, u32)], done: bool) -> TextFound {
    let files = files.iter().map(|(path, lines)| FileWithText {
        folder: PathBuf::from("/work/api"),
        path: PathBuf::from(path),
        repo: None,
        matches: (0..*lines).map(line).collect(),
    });
    TextFound {
        search: TextSearchId(id),
        files: files.collect(),
        searching: Vec::new(),
        failed: Vec::new(),
        cut_short: false,
        done,
    }
}

fn shown(search: &TextSearch) -> Vec<(String, usize)> {
    let ShownText::Found(found) = search.shown() else {
        return Vec::new();
    };
    let files = found.files.iter();
    files
        .map(|file| (file.path_in_folder.display().to_string(), file.lines.len()))
        .collect()
}

fn running(text: &str) -> TextSearch {
    let mut state = TextSearch::default();
    state.want(search(text), &[]);
    state.next_call();
    state.answer(Ok(started(1)));
    state
}

#[test]
fn lines_add_up_while_it_searches() {
    let mut state = running("retry");
    assert_eq!(state.hear(found(1, &[("a.ts", 1)], false)), News::New);
    assert!(state.is_unfinished());
    assert_eq!(state.hear(found(1, &[("b.ts", 1)], true)), News::More);
    let expected = [("a.ts".to_string(), 1), ("b.ts".to_string(), 1)];
    assert_eq!(shown(&state), expected);
    assert!(!state.is_unfinished());
}

#[test]
fn lines_that_come_before_the_answer_count() {
    let mut state = TextSearch::default();
    state.want(search("retry"), &[]);
    state.next_call();
    assert_eq!(state.hear(found(7, &[("old.ts", 1)], false)), News::None);
    assert_eq!(state.hear(found(8, &[("a.ts", 1)], false)), News::None);
    assert_eq!(state.hear(found(8, &[("b.ts", 1)], true)), News::None);
    assert_eq!(state.answer(Ok(started(8))), News::New);
    let expected = [("a.ts".to_string(), 1), ("b.ts".to_string(), 1)];
    assert_eq!(shown(&state), expected);
}

#[test]
fn a_new_search_waits_for_the_answer_and_takes_over_the_rows() {
    let mut state = running("ret");
    state.hear(found(1, &[("old.ts", 1)], false));
    state.want(search("retr"), &[]);
    assert_eq!(state.next_call(), Some(search("retr")));
    state.want(search("retry"), &[]);
    assert_eq!(state.next_call(), None);
    assert_eq!(state.answer(Ok(started(2))), News::None);
    assert_eq!(state.next_call(), Some(search("retry")));
    assert_eq!(state.hear(found(1, &[("old.ts", 1)], false)), News::None);
    state.answer(Ok(started(3)));
    assert_eq!(state.hear(found(2, &[("old.ts", 1)], true)), News::None);
    assert_eq!(shown(&state), [("old.ts".to_string(), 1)]);
    assert!(!state.has_the_newest());
    assert_eq!(state.hear(found(3, &[("new.ts", 1)], true)), News::New);
    assert_eq!(shown(&state), [("new.ts".to_string(), 1)]);
    assert!(state.has_the_newest());
}

#[test]
fn an_empty_field_stops_a_search_that_runs() {
    let mut state = running("retry");
    state.show_instead(ShownText::Nothing);
    assert_eq!(
        state.next_call(),
        Some(search("")).map(|stop| Search { most: 0, ..stop })
    );
    assert_eq!(state.answer(Ok(started(2))), News::None);
    assert_eq!(state.next_call(), None);
    assert_eq!(state.shown(), &ShownText::Nothing);
}

#[test]
fn a_search_that_ended_needs_no_stop() {
    let mut state = running("retry");
    state.hear(found(1, &[], true));
    assert_eq!(state.that_stops_the_last_one(), None);
    state.show_instead(ShownText::Nothing);
    assert_eq!(state.next_call(), None);
}

#[test]
fn a_search_you_left_before_its_answer_is_stopped() {
    let mut state = TextSearch::default();
    state.want(search("retry"), &[]);
    state.next_call();
    state.show_instead(ShownText::Nothing);
    assert_eq!(state.answer(Ok(started(1))), News::None);
    assert!(state.next_call().is_some_and(|call| call.is_for_nothing()));
}

#[test]
fn trying_again_replaces_the_rows() {
    let mut state = running("retry");
    state.hear(found(1, &[("a.ts", 1)], true));
    assert_eq!(state.next_call(), None);
    state.search_again();
    assert_eq!(state.next_call(), Some(search("retry")));
    state.answer(Ok(started(2)));
    assert_eq!(shown(&state), [("a.ts".to_string(), 1)]);
    state.hear(found(2, &[("a.ts", 1)], true));
    assert_eq!(shown(&state), [("a.ts".to_string(), 1)]);
}

#[test]
fn an_error_shows_and_isnt_asked_again_on_its_own() {
    let mut state = TextSearch::default();
    state.want(search("retry"), &[]);
    state.next_call();
    let error = CallError::TimedOut(Duration::from_secs(1));
    assert_eq!(state.answer(Err(error)), News::New);
    assert!(matches!(state.shown(), ShownText::Failed(_)));
    assert_eq!(state.next_call(), None);
    state.search_again();
    assert_eq!(state.next_call(), Some(search("retry")));
}

#[test]
fn it_asks_again_after_takod_comes_back() {
    let mut state = running("retry");
    state.show_instead(ShownText::WaitForTakod);
    state.want(search("retry"), &[]);
    assert_eq!(state.next_call(), Some(search("retry")));
}

#[test]
fn it_asks_again_when_you_type_the_same_text_again() {
    let mut state = running("retry");
    state.hear(found(1, &[("a.ts", 1)], true));
    state.show_instead(ShownText::Nothing);
    assert_eq!(state.next_call(), None);
    state.want(search("retry"), &[]);
    assert_eq!(state.next_call(), Some(search("retry")));
}

#[test]
fn your_lines_take_the_place_of_the_file_and_count() {
    let mut state = TextSearch::default();
    state.want(search("retry"), &[]);
    state.next_call();
    let path = |name: &str| PathBuf::from("/work/api").join(name);
    let yours = YourLines::from([
        (path("b.ts"), vec![line(0), line(1), line(2)]),
        (path("not-walked.ts"), vec![line(0)]),
    ]);
    state.answer(Ok(Started {
        search: TextSearchId(1),
        yours,
    }));
    state.hear(found(1, &[("a.ts", 1), ("b.ts", 0), ("c.ts", 1)], true));
    let expected = [("a.ts".to_string(), 1), ("b.ts".to_string(), 2)];
    assert_eq!(shown(&state), expected);
    let ShownText::Found(found) = state.shown() else {
        panic!("nothing was found");
    };
    assert!(found.is_cut_short);
    assert_eq!(found.lines, 3);
    assert!(!found.files[0].is_yours && found.files[1].is_yours);
}

#[test]
fn your_text_is_searched_under_each_folder_that_holds_it() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path().canonicalize().unwrap();
    let folder = root.join("api");
    fs::create_dir(&folder).unwrap();
    let link = root.join("link");
    std::os::unix::fs::symlink(&folder, &link).unwrap();
    let texts = [YourText {
        real_path: folder.join("net.ts"),
        text: "one\n  retry(retry)\n".into(),
    }];
    let folders = [link.clone(), root.join("gone")];
    let lines = lines_of_yours(&texts, &search("RETRY"), &folders);
    assert_eq!(lines.len(), 1);
    let found = &lines[&link.join("net.ts")];
    let at = TextPlace { line: 1, column: 2 };
    let expected = LineWithText::new(at, "retry(retry)".to_string(), vec![0..5, 6..11]);
    assert_eq!(found, &[expected]);
}
