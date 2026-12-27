use gpui::{AppContext, Context, Window};
use gpui_component::input::{InputEvent, TextareaState};
use tako_protocol::loop_change::LoopChange;
use tako_protocol::loop_file::LoopEntry;

use super::{LoopCanvas, Picked, Words, panel};

impl LoopCanvas {
    pub(super) fn make_the_words(&mut self, window: &mut Window, cx: &mut Context<LoopCanvas>) {
        let fields = self.fields();
        let picked = match &self.picked {
            Some(Picked::Entry { at }) => Some(*at),
            Some(Picked::Arm { .. }) | None => None,
        };
        let entry = picked.and_then(|at| Some((at, fields.as_ref()?.entries.get(at)?.clone())));
        let words = entry.and_then(|(at, entry)| Some((at, words_in(&entry)?)));
        let Some((at, words)) = words else {
            self.words = None;
            return;
        };
        if self.words.as_ref().is_some_and(|own| own.at == at) {
            return;
        }
        let field = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(panel::FEWEST_LINES, panel::MOST_LINES)
                .default_value(words)
        });
        let events = cx.subscribe_in(&field, window, |canvas, _, event, window, cx| {
            if matches!(event, InputEvent::Blur) {
                canvas.save_the_words(window, cx);
            }
        });
        self.words = Some(Words {
            at,
            field,
            _events: events,
        });
    }

    pub(super) fn save_the_words(&mut self, window: &mut Window, cx: &mut Context<LoopCanvas>) {
        let Some(words) = &self.words else {
            return;
        };
        let typed = words.field.read(cx).value().trim().to_string();
        let typed = (!typed.is_empty()).then_some(typed);
        let at = words.at;
        let Some(before) = self
            .fields()
            .and_then(|fields| fields.entries.get(at).cloned())
        else {
            return;
        };
        let after = match before.clone() {
            LoopEntry::Stage(mut stage) => {
                stage.prompt = typed;
                LoopEntry::Stage(stage)
            }
            LoopEntry::CheckGate { .. } => LoopEntry::CheckGate { text: typed },
            LoopEntry::PlanGate => return,
        };
        if words_in(&after).map(|text| text.trim().to_string())
            != words_in(&before).map(|text| text.trim().to_string())
        {
            self.change(LoopChange::Set { at, entry: after }, window, cx);
        }
    }
}

fn words_in(entry: &LoopEntry) -> Option<String> {
    match entry {
        LoopEntry::Stage(stage) => Some(stage.prompt.clone().unwrap_or_default()),
        LoopEntry::CheckGate { text } => Some(text.clone().unwrap_or_default()),
        LoopEntry::PlanGate => None,
    }
}
