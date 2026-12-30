use std::path::{Path, PathBuf};

use gpui::{
    AnyElement, App, Div, ElementId, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, WeakEntity, div,
};

use crate::editor::folders::SessionFolders;
use crate::editor::view::OpenInEditor;
use crate::parts::button::NamedButton;
use crate::session_view::SessionView;
use crate::theme::{TakoTheme, hsla};

pub struct PathLinks<'a> {
    pub view: &'a WeakEntity<SessionView>,
    pub folders: &'a SessionFolders,
    pub worktree: &'a Path,
    pub entry: usize,
}

impl PathLinks<'_> {
    pub fn link(
        &self,
        place: usize,
        path: &Path,
        line: Option<u32>,
        shown: String,
        cx: &App,
    ) -> AnyElement {
        let path = self.worktree.join(path);
        if !self.folders.names(&path) {
            return one_line().child(shown).into_any_element();
        }
        let selector = format!("path-{}-{place}", self.entry);
        let hover = hsla(cx.palette().text);
        one_line()
            .id(ElementId::from(SharedString::from(selector.clone())))
            .button_named(shown.clone())
            .debug_selector(move || selector)
            .cursor_pointer()
            .hover(move |link| link.underline().text_color(hover))
            .on_click(open(self.view.clone(), path, line))
            .child(shown)
            .into_any_element()
    }
}

fn one_line() -> Div {
    div().min_w_0().truncate().text_ellipsis_start()
}

fn open(
    view: WeakEntity<SessionView>,
    path: PathBuf,
    line: Option<u32>,
) -> impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut App) {
    move |_, window, cx| {
        cx.stop_propagation();
        let path = path.clone();
        let file = match line {
            Some(line) => OpenInEditor::at_line(path, line),
            None => OpenInEditor { path, at: None },
        };
        view.update(cx, |view, cx| view.open_file(file, window, cx))
            .ok();
    }
}
