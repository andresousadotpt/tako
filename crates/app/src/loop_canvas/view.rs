use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Bounds, Context, Div, InteractiveElement, IntoElement, KeyDownEvent,
    Modifiers, ParentElement, Pixels, Render, SharedString, Stateful, StatefulInteractiveElement,
    Styled, Window, canvas, div, px,
};
use tako_protocol::definition::CopyOf;
use tako_protocol::loop_file::LoopFields;

use super::layout::{Layout, Size, lay_out, zoom_that_fits};
use super::{CanvasEvent, LoopCanvas, Picked, ZOOM_STEP, Zoom, labels, strip};
use crate::arms_page::labels::why_it_fails;
use crate::model_picker::{self, InAFile, ModelPicks, Picker};
use crate::parts::button::text_button;
use crate::parts::error_line::ASK_AN_AGENT;
use crate::parts::notice::{Notice, notice};
use crate::pull_requests::draw::{main_button, other_button};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const TOOLBAR: f32 = 60.;
const SPACE: f32 = 15.;
const AROUND_THE_LOOP: f32 = 12.;
const BETWEEN: f32 = 20.;

pub(super) struct Drawing {
    pub fields: LoopFields,
    pub layout: Layout,
    pub zoom: f32,
}

impl LoopCanvas {
    pub(super) fn drawing(&self, window: &Window, cx: &Context<LoopCanvas>) -> Option<Drawing> {
        let fields = self.fields()?;
        let is_dragging = cx.has_active_drag() && self.can_change(cx);
        let last = match self.new_stage {
            Some(_) => Some(strip::NAMING),
            None => is_dragging.then_some(strip::EMPTY),
        };
        let width_of = |stage: &_| self.width_of(stage, &fields, window, cx);
        let goes_away = self.stage_that_goes_away(&fields, cx);
        let layout = lay_out(&fields, width_of, last, goes_away);
        let zoom = match self.zoom {
            Zoom::At(zoom) => zoom,
            Zoom::Fit => {
                let room = self.room();
                zoom_that_fits(&layout, room.width, room.height)
            }
        };
        Some(Drawing {
            fields,
            layout,
            zoom,
        })
    }

    pub(super) fn room(&self) -> Size {
        let less = 2. * AROUND_THE_LOOP;
        Size {
            width: f32::from(self.area.width) - less,
            height: f32::from(self.area.height) - less,
        }
    }

    fn head(&self, cx: &Context<LoopCanvas>) -> Div {
        let palette = cx.palette();
        let fields = self.shown.fields.as_ref();
        let shown_name = fields.and_then(|fields| fields.shown_name.clone());
        let title = labels::title(shown_name.as_deref().unwrap_or(&self.name));
        let name = labels::title_without_loop(shown_name.as_deref().unwrap_or(&self.name));
        let place = labels::place(&self.place, &self.repo);
        let back = |id: &'static str, text: &'static str| {
            text_button(div().id(id), text, cx)
                .debug_selector(move || id.to_string())
                .child(text)
                .on_click(cx.listener(|_, _, _, cx| cx.emit(CanvasEvent::Close)))
        };
        let way = div()
            .flex()
            .items_center()
            .gap(px(4.))
            .text_role(TextRole::Body, cx)
            .text_color(hsla(palette.muted))
            .child(back("back-to-the-page", labels::ARMS_AND_LOOPS))
            .child("›")
            .child(back("back-to-the-loops", labels::LOOPS))
            .child("›")
            .child(format!("{name} ({place})"));
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(9.))
            .child(
                div()
                    .text_role(TextRole::Title, cx)
                    .text_color(hsla(palette.text))
                    .child(title),
            )
            .child(way)
    }

    fn notices(&self, cx: &Context<LoopCanvas>) -> Vec<Div> {
        let palette = cx.palette();
        let shown = |title: &'static str, line: String| Notice {
            dot: palette.soon,
            title: title.into(),
            lines: vec![line.into()],
        };
        let shipped = self.is_shipped().then(|| {
            let copy = main_button("copy-the-loop", labels::COPY, cx)
                .on_click(cx.listener(|canvas, _, _, cx| canvas.ask_for_a_copy(cx)));
            let text = shown(labels::TAKO_SHIPS_IT, labels::MAKE_A_COPY.to_string());
            notice(text, vec![copy.into_any_element()], cx)
        });
        let mistake = self.mistake.clone().map(|mistake| {
            let line = labels::mistake(&why_it_fails(&mistake), !self.shown.is_the_file);
            let ask = other_button("ask-about-the-loop", ASK_AN_AGENT, cx).on_click(
                cx.listener(move |_, _, _, cx| cx.emit(CanvasEvent::AskAbout(mistake.clone()))),
            );
            let text = shown(labels::HAS_A_MISTAKE, line);
            notice(text, vec![ask.into_any_element()], cx)
        });
        let left_out = self.left_out.as_ref().map(|left_out| {
            let again = self.can_be_done_again(left_out).then(|| {
                main_button("do-it-again", labels::DO_IT_AGAIN, cx)
                    .on_click(cx.listener(|canvas, _, window, cx| canvas.do_it_again(window, cx)))
                    .into_any_element()
            });
            let (title, line) = match left_out.before {
                Some(_) => (labels::YOU_CHANGED_THE_FILE, labels::NOT_IN_IT),
                None => (
                    labels::CHANGED_WHILE_YOU_TYPED,
                    labels::YOUR_TEXT_IS_NOT_IN_IT,
                ),
            };
            notice(
                shown(title, line.to_string()),
                again.into_iter().collect(),
                cx,
            )
        });
        let refused = self
            .refused
            .clone()
            .or_else(|| self.cant_read.clone())
            .map(|why| {
                let title = match self.refused {
                    Some(_) => labels::STAYED_AS_IT_WAS,
                    None => labels::CANT_SHOW_IT,
                };
                notice(shown(title, why), Vec::new(), cx)
            });
        let named = [
            ("the-loop-is-shipped", shipped),
            ("the-loop-has-a-mistake", mistake),
            ("the-change-is-left-out", left_out),
            ("the-change-is-refused", refused),
        ];
        let named = named.into_iter();
        named
            .filter_map(|(id, notice)| Some(notice?.debug_selector(move || id.to_string())))
            .collect()
    }

    fn ask_for_a_copy(&self, cx: &mut Context<LoopCanvas>) {
        let shown_name = self.shown.fields.as_ref();
        let shown_name = shown_name.and_then(|fields| fields.shown_name.clone());
        cx.emit(CanvasEvent::Copy {
            copy: CopyOf {
                name: self.name.clone(),
                place: self.place.clone(),
            },
            shown_name: shown_name.unwrap_or_else(|| self.name.clone()),
        });
    }

    fn toolbar(&self, drawing: &Drawing, cx: &Context<LoopCanvas>) -> Div {
        let palette = cx.palette();
        let zoom = drawing.zoom;
        let part = |id: &'static str, text: &str| {
            text_button(div().id(id), text.to_string(), cx)
                .debug_selector(move || id.to_string())
                .px(px(5.))
                .child(text.to_string())
        };
        let zooms =
            div()
                .flex()
                .flex_none()
                .items_center()
                .h(px(28.))
                .px(px(5.))
                .rounded(px(6.))
                .border_1()
                .border_color(hsla(palette.border))
                .bg(hsla(palette.background))
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.text_soft))
                .child(part("zoom-out", "−").on_click(
                    cx.listener(move |canvas, _, _, cx| canvas.zoom_by(-ZOOM_STEP, zoom, cx)),
                ))
                .child(div().px(px(2.)).child(labels::percent(zoom)))
                .child(part("zoom-in", "+").on_click(
                    cx.listener(move |canvas, _, _, cx| canvas.zoom_by(ZOOM_STEP, zoom, cx)),
                ))
                .child(part("zoom-to-fit", labels::FIT).on_click(cx.listener(
                    |canvas, _, _, cx| {
                        canvas.zoom = Zoom::Fit;
                        cx.notify();
                    },
                )));
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .h(px(TOOLBAR))
            .px(px(SPACE))
            .child(zooms)
            .child(
                div()
                    .flex()
                    .min_w_0()
                    .items_center()
                    .gap(px(12.))
                    .text_role(TextRole::Detail, cx)
                    .text_color(hsla(palette.muted))
                    .child(one_line(labels::MODEL_FOR_THIS_LOOP))
                    .child(self.loops_model(&drawing.fields, cx)),
            )
    }

    fn loops_model(&self, fields: &LoopFields, cx: &Context<LoopCanvas>) -> AnyElement {
        let connection = self.connection.read(cx);
        let own = fields.model.as_ref();
        let yours = connection.your_model();
        let agent = own.or(yours).and_then(|model| model.agent.as_deref());
        let mut picker = Picker::of(own, yours, agent, connection.agents(), &[]);
        picker.is_off = !self.can_change(cx);
        let picks = ModelPicks::new(cx.entity(), |_, _| {}, LoopCanvas::set_the_loops_model);
        model_picker::render_in_a_file(
            picker,
            InAFile {
                id: "the-loops-model",
                note: labels::PICKS_THE_MODEL,
                clear: labels::USE_YOUR_DEFAULT,
                width: None,
            },
            picks,
            cx,
        )
    }

    fn strip_area(
        &self,
        drawing: &Drawing,
        window: &Window,
        cx: &Context<LoopCanvas>,
    ) -> Stateful<Div> {
        let view = cx.weak_entity();
        let measure = canvas(
            move |bounds: Bounds<Pixels>, _, cx| {
                let view = view.clone();
                cx.defer(move |cx| {
                    view.update(cx, |canvas, cx| canvas.has_the_area(bounds.size, cx))
                        .ok();
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();
        let (width, height) = (
            drawing.layout.width * drawing.zoom,
            drawing.layout.height * drawing.zoom,
        );
        let room = self.room();
        let left = ((room.width - width) / 2.).max(0.) + AROUND_THE_LOOP;
        let top = self.top_of_the_loop(height);
        let loop_on_it = div()
            .flex_none()
            .pl(px(left))
            .pr(px(AROUND_THE_LOOP))
            .pt(px(top))
            .pb(px(AROUND_THE_LOOP))
            .when(self.area.width == px(0.), |area| area.invisible())
            .child(self.strip(drawing, window, cx));
        div()
            .id("loop-area")
            .debug_selector(|| "loop-area".to_string())
            .relative()
            .flex_1()
            .min_h_0()
            .child(measure)
            .child(
                div()
                    .id("loop-scroll")
                    .size_full()
                    .overflow_scroll()
                    .on_click(cx.listener(|canvas, _, window, cx| canvas.pick(None, window, cx)))
                    .child(loop_on_it),
            )
            .children(self.panel(drawing, left, top, cx))
    }

    fn has_the_area(&mut self, area: gpui::Size<Pixels>, cx: &mut Context<LoopCanvas>) {
        if self.area != area {
            self.area = area;
            cx.notify();
        }
    }

    fn top_of_the_loop(&self, height: f32) -> f32 {
        let above = (self.room().height - height) / 3.;
        above.max(0.) + AROUND_THE_LOOP
    }

    fn board(&self, drawing: &Drawing, window: &Window, cx: &Context<LoopCanvas>) -> Div {
        let palette = cx.palette();
        div()
            .debug_selector(|| "loop-canvas".to_string())
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .rounded(px(10.))
            .border_1()
            .border_color(hsla(palette.border))
            .bg(hsla(palette.subtle))
            .overflow_hidden()
            .child(self.toolbar(drawing, cx))
            .child(self.strip_area(drawing, window, cx))
            .children(self.arms_bar(&drawing.fields, cx))
    }
}

pub(super) fn scaled<E: Styled>(element: E, role: TextRole, zoom: f32, cx: &App) -> E {
    let style = role.style();
    element
        .text_role(role, cx)
        .text_size(px(style.size * zoom))
        .line_height(px(style.line_height * zoom))
}

pub(super) fn one_line(text: impl Into<SharedString>) -> Div {
    div().min_w_0().truncate().child(text.into())
}

impl Render for LoopCanvas {
    fn render(&mut self, window: &mut Window, cx: &mut Context<LoopCanvas>) -> impl IntoElement {
        let drawing = self.drawing(window, cx);
        let board = drawing.map(|drawing| {
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .gap(px(BETWEEN))
                .child(self.board(&drawing, window, cx))
                .child(self.file_panel(cx))
        });
        div()
            .id("loop-canvas-page")
            .debug_selector(|| "loop-canvas-page".to_string())
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|canvas, event: &KeyDownEvent, window, cx| {
                let is_undo =
                    event.keystroke.modifiers == Modifiers::command() && event.keystroke.key == "z";
                if event.keystroke.key == "escape" && canvas.menu.is_none() {
                    canvas.leave_what_is_open(window, cx);
                } else if is_undo {
                    canvas.undo_the_move(window, cx);
                }
            }))
            .flex()
            .flex_col()
            .size_full()
            .gap(px(BETWEEN))
            .child(self.head(cx))
            .children(self.notices(cx))
            .when_some(board, |page, board| page.child(board))
    }
}

impl LoopCanvas {
    fn leave_what_is_open(&mut self, window: &mut Window, cx: &mut Context<LoopCanvas>) {
        if cx.stop_active_drag(window) {
            self.dragged = None;
            self.over = None;
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if self.new_stage.take().is_some() || self.picked.is_some() {
            self.pick(None, window, cx);
            cx.stop_propagation();
        }
    }

    pub(super) fn is_picked(&self, picked: &Picked) -> bool {
        self.picked.as_ref() == Some(picked)
    }
}
