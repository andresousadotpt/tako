use gpui::{
    AnyElement, App, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};
use tako_protocol::practice::{ItemRef, PracticeItem, PracticeStopTestParams, Tried};
use tako_terminal::visible;

use super::PracticePage;
use super::card::id_of;
use super::rows::{failed_test_box, small_gray, text_under, your_way_box};
use crate::labels::practice as labels;
use crate::parts::button::{ButtonKind, button};
use crate::parts::working::working;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

impl PracticePage {
    pub(super) fn running(
        &self,
        item: &PracticeItem,
        command: &str,
        cx: &Context<PracticePage>,
    ) -> [AnyElement; 2] {
        let line = div()
            .debug_selector(|| "practice-running".to_string())
            .flex()
            .items_start()
            .gap(px(8.))
            .text_role(TextRole::Body, cx)
            .text_color(hsla(cx.palette().text))
            .child(div().flex_none().pt(px(2.)).child(working(cx)))
            .child(div().min_w_0().child(labels::running(&visible(command))));
        let stopped = item.item.clone();
        let kind = ButtonKind::Secondary;
        let stop = button(id_of("stop", item), labels::STOP, kind, cx)
            .debug_selector(|| "practice-stop".to_string())
            .on_click(cx.listener(move |page, _, _, cx| page.stop_test(&stopped, cx)));
        [
            line.into_any_element(),
            div().flex().child(stop).into_any_element(),
        ]
    }

    pub(super) fn stop_test(&mut self, item: &ItemRef, cx: &mut Context<PracticePage>) {
        let params = PracticeStopTestParams { item: item.clone() };
        let stopping = self.connection.update(cx, |connection, cx| {
            connection.stop_practice_test(params, cx)
        });
        stopping.detach();
    }
}

pub(super) fn what_enter_runs(command: &str, cx: &App) -> AnyElement {
    small_gray(labels::enter_runs(&visible(command)), cx)
        .debug_selector(|| "practice-command".to_string())
        .into_any_element()
}

pub(super) fn what_the_test_said(tried: &Tried, cx: &App) -> Vec<AnyElement> {
    match tried {
        Tried::Passed { says } => vec![your_way_box(says, cx).into_any_element()],
        Tried::Failed { says, output } => {
            let output = Some(output).filter(|output| !output.is_empty());
            let output = output.map(|output| failed_test_box(output, cx).into_any_element());
            let says = says
                .as_deref()
                .map(|says| text_under(&labels::the_code_says(says), cx).into_any_element());
            output.into_iter().chain(says).collect()
        }
    }
}
