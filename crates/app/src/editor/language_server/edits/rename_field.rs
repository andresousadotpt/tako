use gpui::{
    Anchor, AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Styled, Window,
    anchored, point,
};
use gpui_component::input::Input;

use super::labels;
use super::rename::{FieldSays, OpenedBy, RenameField};
use crate::editor::language_server::at_the_line::FROM_THE_EDGE;
use crate::editor::view::EditorView;
use crate::parts::rename_field::{
    FIELD_HEIGHT, FIELD_STARTS_AT, NAME_STARTS_AT, UnderTheField, rename_field,
};
use crate::theme::type_scale::{TextRole, TextRoleExt};

impl RenameField {
    fn under(&self) -> UnderTheField {
        match (&self.says, self.opened_by) {
            (FieldSays::WhichKeys, OpenedBy::Rename) => UnderTheField::Keys(labels::RENAME_KEYS),
            (FieldSays::WhichKeys, OpenedBy::ARefactoring) => {
                UnderTheField::Keys(labels::NEW_NAME_KEYS)
            }
            (FieldSays::ThatItFindsUses, _) => UnderTheField::Working(labels::FINDING_EVERY_USE),
            (FieldSays::WhyNot(why), _) => UnderTheField::Error(why.clone().into()),
        }
    }
}

impl EditorView {
    pub(in crate::editor::language_server) fn render_the_rename_field(
        &self,
        _: &Window,
        cx: &Context<EditorView>,
    ) -> Option<AnyElement> {
        let field = self.language.edits.field.as_ref()?;
        let file = self.shown_file().filter(|file| file.key == field.file)?;
        let name = file.text.read(cx).range_to_bounds(&field.name)?;
        let input = Input::new(&field.input)
            .appearance(false)
            .bordered(false)
            .w_full()
            .p_0()
            .text_role(TextRole::Mono, cx);
        let top = name.top() + (name.size.height - FIELD_HEIGHT) / 2. - FIELD_STARTS_AT;
        let card = rename_field(input.into_any_element(), field.under(), cx)
            .debug_selector(|| "rename-field".to_string())
            .occlude()
            .on_mouse_down_out(cx.listener(|view, _, window, cx| {
                view.cancel_the_rename(window, cx);
            }));
        let placed = anchored()
            .position(point(name.left() - NAME_STARTS_AT, top))
            .anchor(Anchor::TopLeft)
            .snap_to_window_with_margin(FROM_THE_EDGE)
            .child(card);
        Some(placed.into_any_element())
    }

    #[cfg(test)]
    pub fn rename_field_text(&self, cx: &gpui::App) -> Option<String> {
        let field = self.language.edits.field.as_ref()?;
        let under = match field.under() {
            UnderTheField::Keys(keys) => keys.join(" · "),
            UnderTheField::Working(says) => says.to_string(),
            UnderTheField::Error(why) => why.to_string(),
        };
        Some(format!("{}\n{under}", field.input.read(cx).value()))
    }
}
