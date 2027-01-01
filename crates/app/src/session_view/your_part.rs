use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement,
    Styled, Window, div,
};
use tako_protocol::blank::{Blank, BlankState};
use tako_protocol::task::LoopRunState;
use tako_terminal::visible;

use super::SessionView;
use crate::blank_card::in_thread::{how_it_ended, still_yours};
use crate::editor::view::OpenInEditor;
use crate::labels;
use crate::labels::blank::WhatWaits;
use crate::parts::button::NamedButton;

impl SessionView {
    pub fn your_part(&self, blank: &Blank, cx: &App) -> Option<AnyElement> {
        if self.teaches_you(cx) {
            let story = self.side_pane.read(cx).story().read(cx);
            return Some(story.blank_card().clone().into_any_element());
        }
        if blank.is_open() {
            let story = self.side_pane.read(cx).story().read(cx);
            if !story.blank_card().read(cx).is_in_the_diff() {
                return Some(story.blank_card().clone().into_any_element());
            }
            let pane = self.side_pane.clone();
            let show_it = move |_: &mut Window, cx: &mut App| {
                pane.update(cx, |pane, cx| pane.show_your_part(cx));
            };
            let text = labels::blank::still_yours(self.what_waits_for_your_part(cx));
            return Some(still_yours(text, show_it, cx));
        }
        how_it_ended(blank, self.line_the_coach_means(blank, cx), cx)
    }

    fn what_waits_for_your_part(&self, cx: &App) -> WhatWaits {
        let info = self.live(cx).map(|live| live.info());
        if let Some(offer) = info.and_then(|info| self.what_you_can_push(info, cx)) {
            return WhatWaits::ThePush(offer);
        }
        let run = self.task(cx).and_then(|task| task.run.as_ref());
        match run.map(|run| &run.state) {
            Some(LoopRunState::Running | LoopRunState::WaitsForYourPart) => WhatWaits::TheLoop,
            _ => WhatWaits::Nothing,
        }
    }

    fn line_the_coach_means(&self, blank: &Blank, cx: &App) -> Option<AnyElement> {
        let BlankState::Done { check } = &blank.state else {
            return None;
        };
        let at = check.as_ref()?.at.as_ref()?;
        let path = self.live(cx)?.info().path_of_a_change(&at.repo, &at.path)?;
        let (line, pane) = (at.line, self.side_pane.clone());
        let link = div()
            .id("blank-line")
            .button_named(labels::explain::see(&visible(&at.path), line))
            .debug_selector(|| "blank-line".to_string())
            .cursor_pointer()
            .hover(|link| link.underline())
            .on_click(move |_, _, cx| {
                pane.update(cx, |_, cx| {
                    cx.emit(OpenInEditor::at_line(path.clone(), line));
                });
            })
            .child(labels::explain::see(&visible(&at.path), line));
        Some(link.into_any_element())
    }
}
