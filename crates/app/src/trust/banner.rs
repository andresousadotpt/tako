use gpui::{
    App, Context, Div, InteractiveElement, StatefulInteractiveElement, Styled, WeakEntity, px,
};

use super::stage::{Answer, Notice};
use crate::labels;
use crate::parts::banner::{Banner, Tone, banner};
use crate::parts::button::{ButtonKind, button};
use crate::session_view::SessionView;

pub fn render(notice: Notice, cx: &Context<SessionView>) -> Div {
    let label = notice.answer.label();
    let id = match notice.answer {
        Answer::Review(_) => "review-button",
        Answer::StartAgain(_) => "use-the-config",
    };
    let answer = button(id, label, ButtonKind::Primary, cx)
        .py(px(7.))
        .debug_selector(move || id.to_string())
        .on_click(on_answer(notice.answer, cx.weak_entity()));
    let shown = Banner {
        tone: Tone::Question,
        title: notice.title.into(),
        detail: notice.detail.into(),
        ask_error: None,
    };
    banner(shown, vec![answer], cx)
        .debug_selector(|| "trust-banner".to_string())
        .pl_5()
        .pr(px(14.))
}

fn on_answer(
    answer: Answer,
    view: WeakEntity<SessionView>,
) -> impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut App) + 'static {
    move |_, _, cx| {
        let answer = answer.clone();
        view.update(cx, |view, cx| view.answer_the_notice(answer, cx))
            .ok();
    }
}

pub fn review_button(
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut App) + 'static,
    cx: &App,
) -> gpui::Stateful<Div> {
    button("review-arm", labels::REVIEW, ButtonKind::Primary, cx)
        .py(px(7.))
        .debug_selector(|| "review-arm".to_string())
        .on_click(on_click)
}
