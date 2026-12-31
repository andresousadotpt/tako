use gpui::{Context, Window};
use tako_protocol::loop_change::LoopText;

use super::moving::HeldArm;
use super::{LoopCanvas, MenuOf, Picked, Target, file_panel};

impl LoopCanvas {
    pub fn type_in_the_file(
        &mut self,
        text: &str,
        window: &mut Window,
        cx: &mut Context<LoopCanvas>,
    ) {
        file_panel::show_text(&self.file, text, window, cx);
        self.typed(window, cx);
    }

    pub fn write_the_words(
        &mut self,
        text: &str,
        window: &mut Window,
        cx: &mut Context<LoopCanvas>,
    ) {
        if let Some(words) = &self.words {
            let text = text.to_string();
            words
                .field
                .update(cx, |field, cx| field.set_value(text, window, cx));
        }
        self.save_the_words(window, cx);
    }

    pub fn drop_on_a_stage(
        &mut self,
        arm: &str,
        at: usize,
        window: &mut Window,
        cx: &mut Context<LoopCanvas>,
    ) {
        self.drop_an_arm(&from_the_bar(arm), Target::Stage(at), window, cx);
    }

    pub fn drop_on_the_new_stage(
        &mut self,
        arm: &str,
        window: &mut Window,
        cx: &mut Context<LoopCanvas>,
    ) {
        self.drop_an_arm(&from_the_bar(arm), Target::NewStage, window, cx);
    }

    pub fn move_an_arm(
        &mut self,
        arm: &str,
        from: usize,
        to: Option<usize>,
        window: &mut Window,
        cx: &mut Context<LoopCanvas>,
    ) {
        let held = HeldArm {
            name: arm.to_string(),
            from: Some(from),
        };
        let target = to.map_or(Target::NewStage, Target::Stage);
        self.drop_an_arm(&held, target, window, cx);
    }

    pub fn open_the_stages_of_the_arm(
        &mut self,
        window: &mut Window,
        cx: &mut Context<LoopCanvas>,
    ) {
        self.open_menu(MenuOf::StageOfTheArm, window, cx);
    }

    pub fn says_after_a_move(&self) -> Option<&str> {
        self.moved.as_ref().map(|moved| moved.says())
    }

    pub fn pick_a_part(
        &mut self,
        picked: Picked,
        window: &mut Window,
        cx: &mut Context<LoopCanvas>,
    ) {
        self.pick(Some(picked), window, cx);
    }

    pub fn name_a_stage(&mut self, name: &str, window: &mut Window, cx: &mut Context<LoopCanvas>) {
        self.start_a_stage(None, window, cx);
        if let Some(stage) = &self.new_stage {
            let name = name.to_string();
            stage
                .name
                .update(cx, |field, cx| field.set_value(name, window, cx));
        }
    }

    pub fn show_what_was_read(
        &mut self,
        read: LoopText,
        window: &mut Window,
        cx: &mut Context<LoopCanvas>,
    ) {
        self.take(read, window, cx);
        cx.notify();
    }
}

fn from_the_bar(arm: &str) -> HeldArm {
    HeldArm {
        name: arm.to_string(),
        from: None,
    }
}
