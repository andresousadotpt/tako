use gpui::{Context, Window};
use tako_protocol::CallError;
use tako_protocol::loop_file::LoopList;

use super::PaletteView;
use super::one_group::GroupsShown;
use crate::palette::loop_rows::LoopPick;
use crate::palette::loops::{Asked, Typed, with_the_name};
use crate::palette::rows::Pick;

impl PaletteView {
    pub(super) fn read_the_loops(&mut self, cx: &mut Context<PaletteView>) {
        if !self.linked(cx) {
            return self.loops.wait_for_takod();
        }
        let Some(asked) = self.loops.next_call(self.task_folder(cx)) else {
            return;
        };
        let folders = asked.folder.clone().into_iter().collect();
        let reading = self
            .connection
            .update(cx, |connection, cx| connection.list_loops(folders, cx));
        cx.spawn(async move |palette, cx| {
            let answer = reading.await;
            palette
                .update(cx, |palette, cx| palette.loops_read(&asked, answer, cx))
                .ok();
        })
        .detach();
    }

    fn loops_read(
        &mut self,
        asked: &Asked,
        answer: Result<LoopList, CallError>,
        cx: &mut Context<PaletteView>,
    ) {
        self.loops.answer(asked, answer);
        self.list_rows_again(cx);
    }

    pub(super) fn loops_changed(&mut self, cx: &mut Context<PaletteView>) {
        self.loops.read_again();
        self.read_the_loops(cx);
    }

    pub(super) fn text_to_find(&self, cx: &Context<PaletteView>) -> String {
        let typed = self.field.read(cx).value();
        let names_a_loop =
            self.groups_shown == GroupsShown::Every && Typed::read(&typed) != Typed::NoLoop;
        if names_a_loop {
            String::new()
        } else {
            typed.trim().to_string()
        }
    }

    pub(super) fn pick_a_loop(
        &mut self,
        picked: &LoopPick,
        window: &mut Window,
        cx: &mut Context<PaletteView>,
    ) {
        let Some(list) = self.chip_list.take() else {
            self.type_text(&with_the_name(&picked.name, ""), window, cx);
            return;
        };
        let task = &list.task.prompt;
        let text = match self.loops.shown().found() {
            Some(loops) => loops.text_with(&picked.name, task),
            None => with_the_name(&picked.name, task),
        };
        self.field
            .update(cx, |field, cx| field.set_value(text, window, cx));
        self.go_back_to_the_task(window, cx);
    }

    pub(super) fn start_as_urgent(&mut self, cx: &mut Context<PaletteView>) {
        let mut rows = self.groups.iter().flat_map(|group| &group.rows);
        let urgent = rows.find_map(|row| match &row.pick {
            Pick::Urgent(task) if !row.waits => Some(task.clone()),
            _ => None,
        });
        if let Some(task) = urgent {
            self.start_task(task, cx);
        }
    }
}
