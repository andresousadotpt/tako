use std::time::Duration;

use gpui::{Context, InteractiveElement, IntoElement, ParentElement, Styled, Task, px};

use super::{END_BUTTON_HEIGHT, FROM_THE_BOTTOM, TerminalView};
use crate::parts::raised::raised;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const STAYS: Duration = Duration::from_secs(4);
const ABOVE_THE_BUTTON: f32 = 8.;

pub(super) struct CopyNotice {
    text: String,
    _hiding: Task<()>,
}

impl CopyNotice {
    #[cfg(test)]
    pub(super) fn text(&self) -> &str {
        &self.text
    }
}

impl TerminalView {
    pub fn show_copy_notice(&mut self, text: String, cx: &mut Context<TerminalView>) {
        let hiding = cx.spawn(async move |view, cx| {
            cx.background_executor().timer(STAYS).await;
            view.update(cx, |view, cx| {
                view.copy_notice = None;
                cx.notify();
            })
            .ok();
        });
        self.copy_notice = Some(CopyNotice {
            text,
            _hiding: hiding,
        });
        cx.notify();
    }

    pub(super) fn shown_copy_notice(
        &self,
        is_at_end: bool,
        cx: &Context<TerminalView>,
    ) -> Option<impl IntoElement> {
        let notice = self.copy_notice.as_ref()?;
        let bottom = if is_at_end {
            FROM_THE_BOTTOM
        } else {
            FROM_THE_BOTTOM + END_BUTTON_HEIGHT + ABOVE_THE_BUTTON
        };
        Some(
            raised(8., cx)
                .debug_selector(|| "copy-notice".to_string())
                .absolute()
                .right(px(16.))
                .bottom(px(bottom))
                .items_center()
                .h(px(32.))
                .px(px(13.))
                .whitespace_nowrap()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(cx.palette().text_soft))
                .child(notice.text.clone()),
        )
    }
}
