use gpui::{
    AnyElement, App, Bounds, Context, Div, Entity, InteractiveElement, IntoElement, ParentElement,
    Pixels, Render, StatefulInteractiveElement, Styled, Subscription, WeakEntity, Window, div, px,
};
use gpui_component::ElementExt;
use gpui_component::message_scroller::MessageScrollerState;
use tako_protocol::task::{LoopRun, LoopRunState, Plan};

use super::{LoopRunCard, look};
use crate::labels;
use crate::learning_session::in_the_run::strip_of;
use crate::parts::button::{ButtonKind, button};
use crate::session_view::SessionView;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const HEIGHT: f32 = 40.;

pub struct StripInView {
    card: Entity<LoopRunCard>,
    view: WeakEntity<SessionView>,
    is_past_the_strip: bool,
    room: Option<Pixels>,
    _subscription: Subscription,
}

impl StripInView {
    pub fn new(
        card: Entity<LoopRunCard>,
        view: WeakEntity<SessionView>,
        cx: &mut Context<StripInView>,
    ) -> StripInView {
        StripInView {
            _subscription: cx.observe(&card, |_, _, cx| cx.notify()),
            card,
            view,
            is_past_the_strip: false,
            room: None,
        }
    }

    pub fn scrolled(&mut self, is_past_the_strip: bool, cx: &mut Context<StripInView>) {
        if self.is_past_the_strip != is_past_the_strip {
            self.is_past_the_strip = is_past_the_strip;
            cx.notify();
        }
    }

    fn end(&self, run: &LoopRun, cx: &Context<StripInView>) -> Option<AnyElement> {
        match &run.state {
            LoopRunState::WaitsForYou { .. } => Some(self.continue_button(cx).into_any_element()),
            LoopRunState::Stopped { .. } => {
                let view = self.view.clone();
                let show = button(
                    "strip-in-view-show",
                    labels::loop_run::SHOW,
                    ButtonKind::Secondary,
                    cx,
                )
                .debug_selector(|| "strip-in-view-show".to_string())
                .on_click(move |_, _, cx| {
                    view.update(cx, |view, cx| view.scroll_to_the_strip(cx))
                        .ok();
                });
                Some(show.into_any_element())
            }
            _ => run.sent_back.as_ref().map(|back| {
                div()
                    .text_role(TextRole::Detail, cx)
                    .text_color(hsla(cx.palette().soon))
                    .child(labels::loop_run::round(back.round, back.most_rounds))
                    .into_any_element()
            }),
        }
    }

    fn continue_button(&self, cx: &Context<StripInView>) -> impl IntoElement + use<> {
        let kind = if self.card.read(cx).is_going_on {
            ButtonKind::Disabled
        } else {
            ButtonKind::Primary
        };
        let card = self.card.clone();
        button(
            "strip-in-view-continue",
            labels::loop_run::CONTINUE,
            kind,
            cx,
        )
        .debug_selector(|| "strip-in-view-continue".to_string())
        .on_click(move |_, _, cx| card.update(cx, |card, cx| card.go_on(cx)))
    }
}

impl Render for StripInView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<StripInView>) -> impl IntoElement {
        let card = self.card.read(cx);
        let task = card.task(cx).filter(|_| self.is_past_the_strip);
        let shown = task.and_then(|task| Some((task, task.run.as_ref()?)));
        let Some((task, run)) = shown.filter(|(_, run)| run.state != LoopRunState::Done) else {
            return div();
        };
        let strip = match strip_of(task, &card.clock, cx) {
            Some(strip) => strip.row(self.room.map(f32::from), window, cx),
            None => self.stages(run, task.plan.as_ref(), window, cx),
        };
        let palette = cx.palette();
        div()
            .debug_selector(|| "strip-in-view".to_string())
            .block_mouse_except_scroll()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(HEIGHT))
            .pl_5()
            .pr_3()
            .flex()
            .items_center()
            .gap(px(12.))
            .bg(hsla(palette.background))
            .border_b_1()
            .border_color(hsla(palette.border))
            .child(self.measured(strip, cx))
            .children(self.end(run, cx).map(|end| div().flex_none().child(end)))
    }
}

impl StripInView {
    fn stages(&self, run: &LoopRun, plan: Option<&Plan>, window: &Window, cx: &App) -> Div {
        let strip = look::in_one_line(look::strip(run, plan));
        let strip = match self.room {
            Some(room) => look::that_fits(strip, f32::from(room), |strip| strip.width(window, cx)),
            None => strip,
        };
        strip.render(window, cx)
    }

    fn measured(&self, strip: Div, cx: &Context<StripInView>) -> impl IntoElement + use<> {
        let known = self.room;
        let this = cx.weak_entity();
        div().flex_1().min_w_0().child(strip).on_prepaint(
            move |bounds: Bounds<Pixels>, window, cx| {
                let room = Some(bounds.size.width);
                if known != room {
                    window.defer(cx, move |_, cx| {
                        this.update(cx, |this, cx| {
                            this.room = room;
                            cx.notify();
                        })
                        .ok();
                    });
                }
            },
        )
    }
}

pub fn follow_the_scroll(
    strip: Entity<StripInView>,
    strip_row: Option<usize>,
    scroller: Entity<MessageScrollerState>,
) -> impl IntoElement {
    div()
        .absolute()
        .on_prepaint(move |_, window: &mut Window, cx: &mut App| {
            let top = scroller.read(cx).logical_scroll_top();
            let is_past =
                strip_row.is_some_and(|row| (top.item_ix, top.offset_in_item) > (row, px(0.)));
            if strip.read(cx).is_past_the_strip != is_past {
                window.defer(cx, move |_, cx| {
                    strip.update(cx, |strip, cx| strip.scrolled(is_past, cx));
                });
            }
        })
}
