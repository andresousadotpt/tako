use std::fs;
use std::time::{Duration, SystemTime};

use tako_integration::next_notification_named;
use tako_integration::notes::{BROKEN, FROM_A_BOT, Notes, YOURS};
use tako_protocol::client::CallError;
use tako_protocol::learner::Area;
use tako_protocol::note::{
    AreaWithNotes, NoteAbout, NoteId, NoteListParams, NoteListResult, RepoWithNotes, WrittenBy,
};
use tako_protocol::storage::RepoId;
use tako_protocol::types::{InvalidParamsData, NotFoundData, SessionId};
use tako_protocol::{Client, code, method};

const SYNC: &str = "github.com/example/sync-service";
const WEB: &str = "github.com/example/web";
const HOUR: Duration = Duration::from_secs(3_600);

fn everything() -> NoteListParams {
    NoteListParams::default()
}

fn words(query: &str) -> NoteListParams {
    NoteListParams {
        query: query.to_string(),
        ..everything()
    }
}

fn repo(id: &str) -> RepoId {
    RepoId(id.to_string())
}

fn code_area(id: &str, path: &str) -> Area {
    Area::Code {
        repo: repo(id),
        path: path.to_string(),
    }
}

fn concept(name: &str) -> Area {
    Area::Concept {
        name: name.to_string(),
    }
}

fn in_area(area: Area) -> NoteListParams {
    NoteListParams {
        area: Some(area),
        ..everything()
    }
}

fn ids(list: &NoteListResult) -> Vec<&str> {
    list.notes.iter().map(|note| note.note.0.as_str()).collect()
}

fn counts(list: &NoteListResult) -> (u32, u32, u32) {
    (list.total, list.matches, list.matches_without_filters)
}

fn is_found(app: &Client, params: &NoteListParams, expected: &[&str]) {
    let list = app.list_notes(params).unwrap();
    let mut found = ids(&list);
    found.sort_unstable();
    assert_eq!(found, expected, "{params:?}");
}

fn forget_the_walk(app: &Client) {
    app.notifications().try_iter().for_each(drop);
}

fn wait_for_the_list(app: &Client, params: &NoteListParams, expected: &[&str]) {
    loop {
        next_notification_named(app, method::NOTE_CHANGED);
        if ids(&app.list_notes(params).unwrap()) == expected {
            return;
        }
    }
}

fn set_age(notes: &Notes, name: &str, age: Duration) {
    let file = fs::File::options().write(true).open(notes.path(name));
    let changed_at = SystemTime::now() - age;
    file.unwrap().set_modified(changed_at).unwrap();
}

fn invalid_field(error: CallError) -> String {
    let CallError::Rpc(error) = error else {
        panic!("not an answer from takod: {error}");
    };
    assert_eq!(error.code, code::INVALID_PARAMS);
    error.data_as::<InvalidParamsData>().unwrap().field
}

#[test]
fn the_app_hears_of_each_change_you_make_in_another_app() {
    let notes = Notes::new(&[]);
    let (_takod, app) = notes.start();
    forget_the_walk(&app);

    notes.write("work/keys.md", YOURS);
    wait_for_the_list(&app, &words("retry"), &["work/keys"]);

    notes.write("work/keys.md", "# Zebra\n");
    wait_for_the_list(&app, &words("zebra"), &["work/keys"]);
    is_found(&app, &words("retry"), &[]);

    fs::rename(notes.path("work/keys.md"), notes.path("stripes.md")).unwrap();
    wait_for_the_list(&app, &everything(), &["stripes"]);

    fs::remove_file(notes.path("stripes.md")).unwrap();
    wait_for_the_list(&app, &everything(), &[]);
}

#[test]
fn a_change_of_only_the_time_moves_a_note_up() {
    let notes = Notes::new(&[("old.md", "Old.\n"), ("new.md", "New.\n")]);
    set_age(&notes, "old.md", HOUR);
    let (_takod, app) = notes.start();
    assert_eq!(ids(&app.list_notes(&everything()).unwrap()), ["new", "old"]);
    forget_the_walk(&app);
    set_age(&notes, "new.md", 2 * HOUR);
    wait_for_the_list(&app, &everything(), &["old", "new"]);
}

#[test]
fn a_change_while_takod_was_off_is_in_the_list_after_the_walk() {
    let notes = Notes::new(&[
        ("edited.md", "Before.\n"),
        ("gone.md", "Gone.\n"),
        ("same.md", "Same.\n"),
    ]);
    let (takod, app) = notes.start();
    drop(app);
    drop(takod);
    notes.write("edited.md", "# Zebra crossing\n");
    notes.write("added.md", "Added.\n");
    fs::remove_file(notes.path("gone.md")).unwrap();
    let (_takod, app) = notes.start();
    is_found(&app, &everything(), &["added", "edited", "same"]);
    is_found(&app, &words("zebra"), &["edited"]);
}

#[test]
fn a_rebuild_tells_the_app_too() {
    let notes = Notes::new(&[("keys.md", YOURS)]);
    let (_takod, app) = notes.start();
    forget_the_walk(&app);
    app.rebuild_index().unwrap();
    wait_for_the_list(&app, &everything(), &["keys"]);
}

#[test]
fn a_row_holds_the_fields_of_its_note() {
    let notes = Notes::new(&[("work/keys.md", YOURS), ("web.md", FROM_A_BOT)]);
    let (_takod, app) = notes.start();
    let yours = app.get_note(&NoteId("work/keys".to_string())).unwrap();
    assert!(yours.path.ends_with("notes/work/keys.md"));
    assert_eq!(yours.title, "Idempotency keys");
    assert_eq!(yours.first_words, "A retry sends the same write again.");
    assert_eq!((yours.by, yours.name), (Some(WrittenBy::You), None));
    assert_eq!(yours.repo, Some(repo(SYNC)));
    assert_eq!(yours.code, ["src/routes/sync.ts"]);
    assert_eq!(yours.concepts, ["idempotency"]);
    assert_eq!(yours.session, Some(SessionId("add-retry".to_string())));
    assert!(yours.changed_at.ends_with('Z'), "{}", yours.changed_at);
    assert_eq!(yours.error, None);

    let list = app.list_notes(&words("api")).unwrap();
    let from_a_bot = &list.notes[0];
    assert_eq!(from_a_bot.by, Some(WrittenBy::Bot));
    assert_eq!(from_a_bot.name.as_deref(), Some("PR watcher"));
    assert!(
        from_a_bot.first_words.contains("**api**"),
        "{}",
        from_a_bot.first_words
    );
}

#[test]
fn each_filter_narrows_the_list_and_they_add_up() {
    let in_the_folder = YOURS.replace("src/routes/sync.ts", "./src/routes/");
    let notes = Notes::new(&[
        ("yours.md", YOURS),
        ("folder.md", &in_the_folder),
        ("web.md", FROM_A_BOT),
        ("tako.md", "---\nby: tako\n---\nThe retry you explained.\n"),
        ("plain.md", "Only a zebra.\n"),
    ]);
    let (_takod, app) = notes.start();
    let by = |by| NoteListParams {
        by: Some(by),
        ..everything()
    };
    let of_repo = |id| NoteListParams {
        about: Some(NoteAbout::Repo { repo: repo(id) }),
        ..everything()
    };
    is_found(&app, &by(WrittenBy::You), &["folder", "plain", "yours"]);
    is_found(&app, &by(WrittenBy::Bot), &["web"]);
    is_found(&app, &by(WrittenBy::Tako), &["tako"]);
    is_found(&app, &of_repo(SYNC), &["folder", "yours"]);
    for (path, expected) in [
        ("src", vec!["folder", "yours"]),
        ("src/routes/", vec!["folder", "yours"]),
        ("src/routes/sync.ts", vec!["yours"]),
        ("src/rout", vec![]),
        ("", vec!["folder", "yours"]),
    ] {
        is_found(&app, &in_area(code_area(SYNC, path)), &expected);
    }
    is_found(&app, &in_area(code_area(WEB, "src/routes")), &["web"]);
    is_found(&app, &in_area(concept("Idempotency")), &["folder", "yours"]);

    let list = app
        .list_notes(&NoteListParams {
            by: Some(WrittenBy::You),
            about: Some(NoteAbout::Repo { repo: repo(SYNC) }),
            area: Some(code_area(SYNC, "src/routes/sync.ts")),
            ..words("retry")
        })
        .unwrap();
    assert_eq!(ids(&list), ["yours"]);
    assert_eq!(counts(&list), (5, 1, 4));

    let nothing = app
        .list_notes(&NoteListParams {
            by: Some(WrittenBy::Bot),
            about: Some(NoteAbout::Repo { repo: repo(SYNC) }),
            ..words("retry")
        })
        .unwrap();
    assert_eq!(counts(&nothing), (5, 0, 4));
}

#[test]
fn a_concept_finds_the_notes_that_use_its_other_names() {
    let login = "---\nconcepts: [login flow]\n---\nA login.\n";
    let notes = Notes::new(&[
        ("login.md", login),
        ("o-auth.md", "---\nconcepts: [o-auth]\n---\nOAuth.\n"),
    ]);
    let learner = notes.home().join("learner");
    fs::create_dir_all(&learner).unwrap();
    fs::write(
        learner.join("concepts.json"),
        r#"{"concepts": [{"name": "OAuth", "other_names": ["login flow"]}]}"#,
    )
    .unwrap();
    let (_takod, app) = notes.start();
    is_found(&app, &in_area(concept("OAuth")), &["login", "o-auth"]);
    let expected = AreaWithNotes {
        area: concept("OAuth"),
        notes: 2,
    };
    assert_eq!(app.list_note_filters().unwrap().areas, [expected]);
}

#[test]
fn the_filters_offer_what_your_notes_link_to() {
    let other_file = YOURS.replace("sync.ts", "send.ts");
    let notes = Notes::new(&[
        ("yours.md", YOURS),
        ("other.md", &other_file),
        ("web.md", FROM_A_BOT),
        ("no-repo.md", "---\ncode: [src]\n---\nNo repo.\n"),
        ("half.md", BROKEN),
    ]);
    let (_takod, app) = notes.start();
    let filters = app.list_note_filters().unwrap();
    let repos = [(SYNC, 2), (WEB, 1)];
    assert_eq!(
        filters.repos,
        repos.map(|(id, notes)| RepoWithNotes {
            repo: repo(id),
            notes
        })
    );
    let areas = [
        (code_area(SYNC, "src/routes/send.ts"), 1),
        (code_area(SYNC, "src/routes/sync.ts"), 1),
        (code_area(WEB, "src/routes"), 1),
        (concept("idempotency"), 2),
    ];
    assert_eq!(
        filters.areas,
        areas.map(|(area, notes)| AreaWithNotes { area, notes })
    );
    for AreaWithNotes { area, notes } in filters.areas {
        let list = app.list_notes(&in_area(area)).unwrap();
        assert_eq!(list.matches, notes);
    }
}

#[test]
fn the_best_match_comes_first_and_no_words_means_the_newest_first() {
    let notes = Notes::new(&[
        ("title.md", "# Zebra\n\nStripes.\n"),
        ("body.md", "# Animals\n\nA zebra, then a horse.\n"),
    ]);
    set_age(&notes, "title.md", HOUR);
    let (_takod, app) = notes.start();
    let found = |params: &NoteListParams| app.list_notes(params).unwrap();
    assert_eq!(ids(&found(&words("zebra"))), ["title", "body"]);
    assert_eq!(ids(&found(&everything())), ["body", "title"]);
    assert_eq!(ids(&found(&words(" -- "))), ["body", "title"]);
}

#[test]
fn a_long_list_comes_in_parts() {
    let names: Vec<String> = (0..230).map(|number| format!("{number:03}.md")).collect();
    let files: Vec<(&str, &str)> = names
        .iter()
        .map(|name| (name.as_str(), "Zebra.\n"))
        .collect();
    let notes = Notes::new(&files);
    let (_takod, app) = notes.start();
    let part = |offset, limit| {
        let params = NoteListParams {
            offset,
            limit,
            ..words("zebra")
        };
        app.list_notes(&params).unwrap()
    };
    assert_eq!(part(0, None).notes.len(), 100);
    assert_eq!(part(0, Some(1_000)).notes.len(), 200);
    assert_eq!(part(500, None).notes.len(), 0);
    assert_eq!(counts(&part(500, None)), (230, 230, 230));
    let parts = [part(0, None), part(100, None), part(200, None)];
    let mut all: Vec<&str> = parts.iter().flat_map(ids).collect();
    all.sort_unstable();
    all.dedup();
    assert_eq!(all.len(), 230);
}

#[test]
fn a_note_tako_cant_read_stays_in_the_list_with_the_reason() {
    let notes = Notes::new(&[("half.md", BROKEN), ("fine.md", YOURS)]);
    fs::write(notes.path("big.md"), "zebra ".repeat(200_000)).unwrap();
    fs::write(notes.path("picture.md"), b"zebra caf\xe9").unwrap();
    let (_takod, app) = notes.start();
    is_found(&app, &everything(), &["big", "fine", "half", "picture"]);
    is_found(&app, &words("half"), &["half"]);
    let of_repo = NoteListParams {
        about: Some(NoteAbout::Repo { repo: repo(SYNC) }),
        ..everything()
    };
    is_found(&app, &of_repo, &["fine"]);
    let error_of = |id: &str| {
        let note = app.get_note(&NoteId(id.to_string())).unwrap();
        assert_eq!((note.by, note.repo), (None, None), "{id}");
        note.error.unwrap()
    };
    let half = error_of("half");
    assert!(half.path.ends_with("notes/half.md"));
    assert!(half.line.is_some() && !half.message.is_empty(), "{half:?}");
    for id in ["big", "picture"] {
        let error = error_of(id);
        assert!(error.line.is_none() && !error.message.is_empty());
    }
}

#[test]
fn takod_refuses_an_id_that_leaves_your_notes() {
    let notes = Notes::new(&[("keys.md", YOURS), (".trash/2026-12-29/gone.md", YOURS)]);
    let (_takod, app) = notes.start();
    for id in [
        "",
        "../settings",
        "work/../../settings",
        "/etc/hosts",
        ".trash/2026-12-29/gone",
    ] {
        let refused = app.get_note(&NoteId(id.to_string())).unwrap_err();
        assert_eq!(invalid_field(refused), "note", "{id:?}");
    }
    let missing = app.get_note(&NoteId("missing".to_string())).unwrap_err();
    let CallError::Rpc(error) = missing else {
        panic!("not an answer from takod: {missing}");
    };
    assert_eq!(error.code, code::NOT_FOUND);
    let data = error.data_as::<NotFoundData>().unwrap();
    assert_eq!((data.kind.as_str(), data.id.as_str()), ("note", "missing"));
}
