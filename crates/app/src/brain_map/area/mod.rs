pub(super) mod card;

use gpui::{Context, Task};
use tako_protocol::CallError;
use tako_protocol::learner::{Area, LearnerAreaResult, LearnerKnowParams, MapArea};
use tako_protocol::storage::RepoId;

use super::BrainMap;

pub(super) struct PickedArea {
    pub picked: Option<Picked>,
    you_know: Vec<(RepoId, String)>,
    cant_mark: Option<String>,
    looking: Task<()>,
    marking: Task<()>,
}

pub(super) struct Picked {
    pub repo: RepoId,
    pub area: MapArea,
    known: Option<LearnerAreaResult>,
}

impl Picked {
    fn is(&self, repo: &RepoId, path: &str) -> bool {
        self.repo == *repo && self.area.path == path
    }
}

impl PickedArea {
    pub fn none() -> PickedArea {
        PickedArea {
            picked: None,
            you_know: Vec::new(),
            cant_mark: None,
            looking: Task::ready(()),
            marking: Task::ready(()),
        }
    }

    pub fn is_picked(&self, repo: &RepoId, path: &str) -> bool {
        self.picked.as_ref().is_some_and(|own| own.is(repo, path))
    }

    fn you_said_so(&self, picked: &Picked) -> bool {
        let mut said = self.you_know.iter();
        said.any(|(repo, path)| picked.is(repo, path))
    }
}

impl BrainMap {
    pub(super) fn pick_the_area(
        &mut self,
        repo: RepoId,
        area: MapArea,
        cx: &mut Context<BrainMap>,
    ) {
        self.area.picked = Some(Picked {
            repo,
            area,
            known: None,
        });
        self.area.cant_mark = None;
        self.look_at_the_picked_area(cx);
        cx.notify();
    }

    pub(super) fn look_at_the_picked_area(&mut self, cx: &mut Context<BrainMap>) {
        let Some(picked) = &self.area.picked else {
            return;
        };
        let repo = picked.repo.clone();
        let path = picked.area.path.clone();
        let area = Area::Code {
            repo: repo.clone(),
            path: path.clone(),
        };
        let looking = self
            .connection
            .update(cx, |connection, cx| connection.learner_area(area, cx));
        self.area.looking = cx.spawn(async move |page, cx| {
            let Ok(known) = looking.await else { return };
            page.update(cx, |page, cx| {
                let picked = page.area.picked.as_mut();
                if let Some(picked) = picked.filter(|own| own.is(&repo, &path)) {
                    picked.known = Some(known);
                    cx.notify();
                }
            })
            .ok();
        });
    }

    fn mark_as_known(&mut self, undo: bool, cx: &mut Context<BrainMap>) {
        let Some(picked) = &self.area.picked else {
            return;
        };
        let repo = picked.repo.clone();
        let path = picked.area.path.clone();
        let params = LearnerKnowParams {
            repo: repo.clone(),
            path: path.clone(),
            undo,
        };
        let marking = self
            .connection
            .update(cx, |connection, cx| connection.learner_know(params, cx));
        self.area.cant_mark = None;
        self.area.marking = cx.spawn(async move |page, cx| {
            let marked = marking.await;
            page.update(cx, |page, cx| {
                match marked {
                    Ok(_) => {
                        let marked = (repo, path);
                        page.area.you_know.retain(|own| *own != marked);
                        if !undo {
                            page.area.you_know.push(marked);
                        }
                        page.read_what_is_shown(cx);
                    }
                    Err(CallError::Closed) => {}
                    Err(error) => page.area.cant_mark = Some(error.to_string()),
                }
                cx.notify();
            })
            .ok();
        });
    }
}

pub(super) fn is_a_folder(path: &str) -> bool {
    path.ends_with('/')
}
