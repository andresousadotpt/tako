pub(super) mod boxes;
pub(super) mod list;
mod treemap;
mod view;

use gpui::{AppContext, Context, Entity, Subscription, Task, Window};
use gpui_component::input::{InputEvent, InputState};
use tako_protocol::CallError;
use tako_protocol::learner::{LearnerMapParams, LearnerMapResult, MapArea, MapSort};

use super::area::{Picked, is_a_folder};
use super::{BrainMap, Part, View};

const TOP: &str = "";

pub(super) struct RepoMap {
    folder: String,
    filter: Entity<InputState>,
    filter_says: String,
    pub(super) sort: MapSort,
    drawn: Part<LearnerMapResult>,
    drawing: Task<()>,
    _typed: Subscription,
}

impl RepoMap {
    pub fn new(window: &mut Window, cx: &mut Context<BrainMap>) -> RepoMap {
        let filter = cx.new(|cx| InputState::new(window, cx));
        let typed = cx.subscribe(&filter, |page, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                page.read_the_map(cx);
            }
        });
        RepoMap {
            folder: TOP.to_string(),
            filter,
            filter_says: String::new(),
            sort: MapSort::default(),
            drawn: Part::NotRead,
            drawing: Task::ready(()),
            _typed: typed,
        }
    }

    pub fn start_at_the_top(&mut self) {
        self.folder = TOP.to_string();
        self.drawn = Part::NotRead;
    }

    pub fn drawn(&self) -> Option<&LearnerMapResult> {
        self.drawn.read()
    }

    fn is_all_new(&self) -> bool {
        self.drawn().is_some_and(|map| {
            let is_new = |area: &MapArea| area.level == 0 && !area.you_opened_one;
            map.known_percent == 0 && map.boxes.iter().all(is_new)
        })
    }
}

impl BrainMap {
    pub(super) fn read_the_map(&mut self, cx: &mut Context<BrainMap>) {
        if self.view != View::RepoMap {
            return;
        }
        let Some(repo) = self.repo_on_the_map().cloned() else {
            return;
        };
        let params = LearnerMapParams {
            repo,
            folder: self.map.folder.clone(),
            filter: self.map.filter.read(cx).value().trim().to_string(),
            sort: self.map.sort,
        };
        let drawing = self
            .connection
            .update(cx, |connection, cx| connection.learner_map(params, cx));
        self.map.drawing = cx.spawn(async move |page, cx| {
            let drawn = drawing.await;
            page.update(cx, |page, cx| {
                match drawn {
                    Ok(map) => page.show_the_map(map, cx),
                    Err(CallError::Closed) => {}
                    Err(error) => page.map.drawn = Part::Failed(error.to_string()),
                }
                cx.notify();
            })
            .ok();
        });
    }

    fn show_the_map(&mut self, map: LearnerMapResult, cx: &mut Context<BrainMap>) {
        let repo = self.repo_on_the_map().cloned();
        let is_ours = |picked: &&mut Picked| Some(&picked.repo) == repo.as_ref();
        if let Some(picked) = self.area.picked.as_mut().filter(is_ours) {
            let mut areas = map.boxes.iter().chain(&map.rows);
            if let Some(now) = areas.find(|area| area.path == picked.area.path) {
                picked.area = now.clone();
            }
        }
        self.map.drawn = Part::Read(map);
        self.look_at_the_picked_area(cx);
    }

    pub fn open_the_folder(
        &mut self,
        folder: String,
        window: &mut Window,
        cx: &mut Context<BrainMap>,
    ) {
        self.area.picked = None;
        self.map.folder = folder;
        self.map
            .filter
            .update(cx, |filter, cx| filter.set_value("", window, cx));
        self.read_the_map(cx);
        cx.notify();
    }

    fn is_picked_here(&self, path: &str) -> bool {
        let repo = self.repo_on_the_map();
        repo.is_some_and(|repo| self.area.is_picked(repo, path))
    }

    fn pick_a_box(&mut self, area: MapArea, window: &mut Window, cx: &mut Context<BrainMap>) {
        let Some(repo) = self.repo_on_the_map().cloned() else {
            return;
        };
        if self.area.is_picked(&repo, &area.path) && is_a_folder(&area.path) {
            self.open_the_folder(area.path, window, cx);
        } else {
            self.pick_the_area(repo, area, cx);
        }
    }

    #[cfg(test)]
    pub fn pick_the_path(&mut self, path: &str, window: &mut Window, cx: &mut Context<BrainMap>) {
        let map = self.map.drawn().expect("a map");
        let mut areas = map.boxes.iter().chain(&map.rows);
        let area = areas
            .find(|area| area.path == path)
            .expect("an area")
            .clone();
        self.pick_a_box(area, window, cx);
    }
}
