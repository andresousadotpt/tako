use std::path::{Path, PathBuf};
use std::sync::Arc;

use tako_protocol::RpcError;
use tako_protocol::loop_file::{LoopEntry, LoopFields, LoopLearning};
use tako_protocol::repo_settings::LearningDial;
use tako_protocol::storage::RepoId;
use tako_protocol::task::{LoopChoice, LoopLevel, LoopSource};

use super::cast::{Cast, find_loop};
use super::for_task::{ForThisTask, PickedBy};
use super::record::TaskRun;
use super::runner;
use super::start::{Beginning, pick, reading};
use crate::arm_file_methods::read_definitions;
use crate::bots::record::own_arm;
use crate::daemon::Daemon;
use crate::definitions::Places;
use crate::definitions::bot::why_no_bot_can_run;
use crate::definitions::loop_file::Loop;
use crate::sessions::file::SessionFile;
use crate::tasks;

const NO_FOLDER: &str = "The bot has no folder to work in.";

pub async fn find(
    daemon: &Arc<Daemon>,
    folder: Option<&Path>,
    name: &str,
) -> Result<Places<Loop>, RpcError> {
    let folders = folder.map(PathBuf::from).into_iter().collect();
    let loops = read_definitions(daemon, folders, Places::read_loops).await?;
    let found = match find_loop(&loops, name) {
        Some(Ok(found)) => found,
        Some(Err(error)) => return Err(RpcError::invalid_request(error.message)),
        None => {
            let message = format!("No loop is named {name}.");
            return Err(RpcError::invalid_request(message));
        }
    };
    match why_no_bot_can_run(&found.name, &found.fields) {
        Some(why) => Err(RpcError::invalid_request(why)),
        None => Ok(loops),
    }
}

pub async fn start(
    daemon: &Arc<Daemon>,
    file: &SessionFile,
    name: &str,
    task: &str,
) -> Result<(), RpcError> {
    let no_folder = || RpcError::invalid_request(NO_FOLDER);
    let own = own_arm(file).ok_or_else(no_folder)?;
    let place = own.place.clone().ok_or_else(no_folder)?;
    let folder = file.folder_of(&own.repo).ok_or_else(no_folder)?;
    let folders: Vec<(PathBuf, RepoId)> = vec![(folder.to_path_buf(), own.repo.clone())];
    let loops = find(daemon, Some(folder), name).await?;
    let for_task = for_this_task(daemon, task, &folders).await?;
    let cast = Cast::read(daemon, &file.session, &folders).await?;
    let cast = cast.for_task(for_task.clone());
    let choice = choice_of(name);
    let picked = with_nobody_there(pick(&loops, &cast, choice.clone())?);
    let beginning = Beginning {
        session: &file.session,
        agent: &own.agent,
        file,
        folders: &folders,
        cast: &cast,
        picked: &picked,
        for_task: &for_task,
        dial: LearningDial::Ship,
        has_a_retro: false,
    };
    let id = tasks::add_task(daemon, &file.session, task)?;
    let plan = beginning.plan(daemon, &choice);
    tasks::set_plan(daemon, &file.session, &id, plan)?;
    let places = vec![(own.repo.clone(), place)];
    let run = TaskRun {
        for_a_bot: true,
        ..beginning.run(id, task.to_string(), places, None)
    };
    runner::begin(daemon, run, cast).await?;
    Ok(())
}

fn choice_of(name: &str) -> LoopChoice {
    let level = LoopLevel {
        from: LoopSource::Task,
        name: Some(name.to_string()),
        repo: None,
    };
    LoopChoice {
        runs: name.to_string(),
        levels: vec![level],
    }
}

async fn for_this_task(
    daemon: &Arc<Daemon>,
    task: &str,
    folders: &[(PathBuf, RepoId)],
) -> Result<ForThisTask, RpcError> {
    let mut reading = reading(daemon, task, None, folders).await?;
    reading.found.known = true;
    Ok(ForThisTask::new(reading, PickedBy::You, folders.len()))
}

fn with_nobody_there(picked: Loop) -> Loop {
    let without_its_question = |entry| match entry {
        LoopEntry::Stage(mut stage) => {
            stage.question = None;
            LoopEntry::Stage(stage)
        }
        gate => gate,
    };
    let entries = picked.fields.entries.into_iter();
    let entries = entries
        .filter(|entry| *entry != LoopEntry::PlanGate)
        .map(without_its_question)
        .collect();
    Loop {
        name: picked.name,
        fields: LoopFields {
            learning: LoopLearning::None,
            entries,
            ..picked.fields
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::definitions::shipped_loops;

    fn shipped(name: &str) -> Loop {
        let mut all = shipped_loops().into_iter();
        all.find(|own| own.name == name).unwrap()
    }

    #[test]
    fn a_loop_of_a_bot_has_no_gate_no_question_and_teaches_nothing() {
        for name in ["feature", "explore", "learning", "urgent"] {
            let fields = with_nobody_there(shipped(name)).fields;
            assert!(!fields.entries.contains(&LoopEntry::PlanGate), "{name}");
            assert!(fields.stages().all(|stage| stage.question.is_none()));
            assert_eq!(fields.learning, LoopLearning::None);
        }
    }
}
