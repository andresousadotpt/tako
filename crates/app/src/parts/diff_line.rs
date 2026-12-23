use gpui::{App, Div, FontFeatures, ParentElement, Pixels, Styled, div, px};
use tako_protocol::trust::{DiffLine, LineChange};

use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const MARK_WIDTH: Pixels = px(13.2);

pub fn diff_line(line: &DiffLine, has_marks: bool, height: Pixels, cx: &App) -> Div {
    let palette = cx.palette();
    let (mark, fill, color) = match line.change {
        LineChange::Same if has_marks => ("", None, palette.text),
        LineChange::Same => ("", None, palette.text_soft),
        LineChange::Added => ("+", Some(palette.success_box), palette.success),
        LineChange::Removed => ("−", Some(palette.error_box), palette.error),
    };
    let row = div()
        .flex()
        .flex_none()
        .w_full()
        .min_h(height)
        .px_3()
        .text_role(TextRole::MonoSmall, cx)
        .line_height(height)
        .font_features(FontFeatures::disable_ligatures())
        .text_color(hsla(color))
        .children(has_marks.then(|| div().flex_none().w(MARK_WIDTH).child(mark)))
        .child(div().flex_1().min_w_0().child(line.text.clone()));
    match fill {
        Some(fill) => row.bg(hsla(fill)),
        None => row,
    }
}
