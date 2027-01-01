use gpui_kit_assets::IconName;

use crate::labels;
use crate::labels::learning_session::THE_PICK;
use crate::labels::palette_loops::{
    AUTO as AUTO_NAME, LOOPS, READING, SAME_TASK_URGENT, TAKO_PICKS, cant_read, loop_for,
    no_loop_is_named, no_loop_matches,
};
use crate::palette::loops::{AUTO, ListedLoop, LoopOfTask, ShownLoops, Typed, URGENT};
use crate::palette::rows::{
    Candidate, Group, Lists, Mark, NewTask, Note, Pick, Row, new_session_row, ranked_rows,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoopPick {
    pub name: String,
    pub repo: Option<String>,
    pub runs_now: bool,
}

pub fn groups(query: &str, lists: &Lists) -> Option<Vec<Group>> {
    match Typed::read(query) {
        Typed::NoLoop => None,
        Typed::PartOfAName(part) => Some(vec![with_part_of_the_name(part, lists)]),
        Typed::WholeName(name) => Some(vec![with_the_name(name, lists)]),
        Typed::NameAndTask { name, task } => Some(with_a_task(name, task, query.trim(), lists)),
    }
}

pub fn urgent_row(task: &NewTask, lists: &Lists) -> Option<Row> {
    let has_it = lists.loops.found().is_some_and(|loops| loops.has(URGENT));
    (has_it && task.runs.name() != URGENT).then(|| Row {
        pick: Pick::Urgent(NewTask {
            runs: LoopOfTask::Named(URGENT.to_string()),
            ..task.clone()
        }),
        mark: Mark::Icon(IconName::Zap),
        title: SAME_TASK_URGENT.to_string(),
        detail: None,
        badges: Vec::new(),
        waits: !lists.linked,
        card: false,
    })
}

pub fn new_session(task: &str, runs: LoopOfTask, card: bool, lists: &Lists) -> Group {
    let row = new_session_row(task, runs, card, lists);
    let urgent = match &row.pick {
        Pick::NewSession(task) if card => urgent_row(task, lists),
        _ => None,
    };
    Group::of_rows(
        labels::NEW_SESSION,
        std::iter::once(row).chain(urgent).collect(),
    )
}

pub fn for_a_task(query: &str, task: &NewTask, lists: &Lists) -> Group {
    let runs = task.runs.name();
    let auto = Candidate {
        names: vec![AUTO_NAME.to_string()],
        row: Row {
            title: AUTO_NAME.to_string(),
            ..row(
                &ListedLoop {
                    name: AUTO.to_string(),
                    about: TAKO_PICKS.to_string(),
                    repo: None,
                },
                runs,
            )
        },
    };
    let listed = candidates(lists, runs);
    let every: Vec<Candidate> = std::iter::once(auto).chain(listed).collect();
    let rows = matching(query, every);
    let no_match = Note::Info(no_loop_matches(query.trim()));
    Group {
        notes: rows.is_empty().then_some(no_match).into_iter().collect(),
        ..Group::of_rows(loop_for(&task.prompt), rows)
    }
}

fn with_part_of_the_name(part: &str, lists: &Lists) -> Group {
    let rows = matching(part, candidates(lists, ""));
    match why_no_loops(lists.loops) {
        Some(why) => only_a_note(why),
        None if rows.is_empty() => only_a_note(Note::Info(no_loop_is_named(part))),
        None => Group::of_rows(LOOPS, rows),
    }
}

fn with_the_name(name: &str, lists: &Lists) -> Group {
    let mut named = candidates(lists, "").into_iter();
    let named = named.find(|candidate| candidate.names == [name]);
    match (why_no_loops(lists.loops), named) {
        (Some(why), _) => only_a_note(why),
        (None, Some(_)) if opens_the_pick(name) => {
            let runs = LoopOfTask::Named(name.to_string());
            let row = new_session_row("", runs, lists.linked, lists);
            Group::of_rows(labels::NEW_SESSION, vec![row])
        }
        (None, Some(named)) => Group::of_rows(LOOPS, vec![named.row]),
        (None, None) => only_a_note(Note::Info(no_loop_is_named(name))),
    }
}

pub fn opens_the_pick(name: &str) -> bool {
    THE_PICK.strip_prefix('/') == Some(name)
}

fn with_a_task(name: &str, task: &str, typed: &str, lists: &Lists) -> Vec<Group> {
    let card = lists.linked;
    let Some(loops) = lists.loops.found() else {
        return vec![Group::of_rows(
            labels::NEW_SESSION,
            vec![new_session_row(
                typed,
                lists.loops.by_default(),
                card,
                lists,
            )],
        )];
    };
    if loops.has(name) {
        let runs = LoopOfTask::Named(name.to_string());
        return vec![new_session(task, runs, card, lists)];
    }
    let with_the_whole_text = new_session_row(typed, lists.loops.by_default(), card, lists);
    vec![
        only_a_note(Note::Info(no_loop_is_named(name))),
        Group::of_rows(labels::NEW_SESSION, vec![with_the_whole_text]),
    ]
}

fn why_no_loops(loops: &ShownLoops) -> Option<Note> {
    match loops {
        ShownLoops::WaitForTakod => Some(Note::Info(labels::WAITING_FOR_TAKOD.to_string())),
        ShownLoops::Reading => Some(Note::Info(READING.to_string())),
        ShownLoops::Failed(why) => Some(Note::Error(cant_read(why))),
        ShownLoops::Found(_) => None,
    }
}

fn only_a_note(note: Note) -> Group {
    Group {
        notes: vec![note],
        ..Group::with_heading(LOOPS)
    }
}

fn matching(query: &str, candidates: Vec<Candidate>) -> Vec<Row> {
    if query.trim().is_empty() {
        candidates
            .into_iter()
            .map(|candidate| candidate.row)
            .collect()
    } else {
        ranked_rows(query, &candidates, candidates.len()).0
    }
}

fn candidates(lists: &Lists, runs: &str) -> Vec<Candidate> {
    let listed = lists.loops.found().map_or(&[][..], |loops| &loops.listed);
    listed
        .iter()
        .map(|listed| Candidate {
            names: vec![listed.name.clone()],
            row: row(listed, runs),
        })
        .collect()
}

fn row(listed: &ListedLoop, runs: &str) -> Row {
    Row {
        pick: Pick::Loop(LoopPick {
            name: listed.name.clone(),
            repo: listed.repo.clone(),
            runs_now: listed.name == runs,
        }),
        mark: Mark::Nothing,
        title: format!("/{}", tako_terminal::visible(&listed.name)),
        detail: Some(listed.about.clone()),
        badges: Vec::new(),
        waits: false,
        card: false,
    }
}
