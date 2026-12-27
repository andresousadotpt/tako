use gpui::{AppContext, Context, Entity, Subscription, Window};
use tako_protocol::arm_file::ArmFileList;
use tako_protocol::definition::{DefinitionKind, DefinitionPlace, NewDefinitionPlace};

use super::arm_rows::arm_rows;
use super::new_file::Original;
use super::{ArmsPage, Tab};
use crate::loop_canvas::{CanvasEvent, LoopCanvas, Opened};

pub(super) struct OpenCanvas {
    pub view: Entity<LoopCanvas>,
    _events: Subscription,
}

impl ArmsPage {
    pub fn open_the_canvas(
        &mut self,
        name: &str,
        place: &DefinitionPlace,
        window: &mut Window,
        cx: &mut Context<ArmsPage>,
    ) {
        self.close_the_canvas(cx);
        self.tab = Tab::Loops;
        self.trouble = None;
        let repo = match place {
            DefinitionPlace::Repo { folder, .. } => self.name_of(folder, cx),
            DefinitionPlace::Yours { .. } | DefinitionPlace::Shipped => String::new(),
        };
        let opened = Opened {
            name: name.to_string(),
            place: place.clone(),
            repo,
            arms: self.arms.clone(),
        };
        let connection = self.connection.clone();
        let view = cx.new(|cx| LoopCanvas::new(connection, opened, window, cx));
        let events = cx.subscribe_in(&view, window, ArmsPage::heard_the_canvas);
        self.canvas = Some(OpenCanvas {
            view,
            _events: events,
        });
        cx.notify();
    }

    pub(super) fn open_the_new_loop(
        &mut self,
        name: &str,
        place: &NewDefinitionPlace,
        path: std::path::PathBuf,
        window: &mut Window,
        cx: &mut Context<ArmsPage>,
    ) {
        let place = match place {
            NewDefinitionPlace::You => DefinitionPlace::Yours { path },
            NewDefinitionPlace::Repo { folder } => DefinitionPlace::Repo {
                folder: folder.clone(),
                path,
            },
        };
        self.open_the_canvas(name, &place, window, cx);
    }

    pub(super) fn close_the_canvas(&mut self, cx: &mut Context<ArmsPage>) {
        if let Some(canvas) = self.canvas.take() {
            canvas.view.update(cx, |canvas, cx| canvas.leave(cx));
            self.canvas_you_left = Some(canvas.view);
            cx.notify();
        }
    }

    pub(super) fn give_the_canvas(&self, arms: &ArmFileList, cx: &mut Context<ArmsPage>) {
        if let Some(canvas) = &self.canvas {
            let arms = arms.clone();
            canvas
                .view
                .update(cx, |canvas, cx| canvas.set_arms(arms, cx));
        }
    }

    #[cfg(test)]
    pub fn canvas(&self) -> Option<Entity<LoopCanvas>> {
        self.canvas.as_ref().map(|canvas| canvas.view.clone())
    }

    fn heard_the_canvas(
        &mut self,
        _: &Entity<LoopCanvas>,
        event: &CanvasEvent,
        window: &mut Window,
        cx: &mut Context<ArmsPage>,
    ) {
        match event {
            CanvasEvent::Close => self.close_the_canvas(cx),
            CanvasEvent::Copy { copy, shown_name } => {
                let original = Original {
                    copy: copy.clone(),
                    shown_name: shown_name.clone(),
                };
                self.copy(DefinitionKind::Loop, original, window, cx);
            }
            CanvasEvent::OpenTheArm { name, folder } => {
                let rows = arm_rows(&self.arms, &self.loops.files, folder.as_deref());
                if let Some(row) = rows.into_iter().find(|row| row.name == *name) {
                    self.edit(DefinitionKind::Arm, &row.name, &row.place, window, cx);
                }
            }
            CanvasEvent::AskAbout(error) => self.ask_about(error, cx),
        }
    }
}
