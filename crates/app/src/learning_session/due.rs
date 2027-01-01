use gpui::{
    AnyElement, App, AppContext, Context, Div, Entity, FocusHandle, Focusable, InteractiveElement,
    IntoElement, KeyBinding, ParentElement, Render, Stateful, StatefulInteractiveElement, Styled,
    Subscription, Window, actions, div, px,
};
use gpui_component::input::Escape;
use tako_protocol::learning_session::{DueItem, TaskDueParams};
use tako_protocol::practice::{SetAside, Verdict};
use tako_protocol::task::TaskId;
use tako_protocol::types::SessionId;

use super::row::{Ground, row, says, trouble};
use super::step_card::{Shows, what_shows};
use crate::connection::Connection;
use crate::labels::{learning_session as texts, practice};
use crate::parts::button::{ButtonKind, button, text_button};
use crate::parts::question_card::{question_card_on_its_own, question_title};
use crate::practice_page::in_a_session::Stands;
use crate::practice_page::{ClosePopover, PracticePage, today};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const KEY_CONTEXT: &str = "DueItems";
const DOT_WIDTH: f32 = 14.;
const DOT_HEIGHT: f32 = 4.;

actions!(due_items, [SkipTheRest]);

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("escape", SkipTheRest, Some(KEY_CONTEXT))]);
}

struct Round {
    task: TaskId,
    items: Vec<DueItem>,
    place: usize,
    page: Option<Entity<PracticePage>>,
    is_ending: bool,
    trouble: Option<String>,
    _page: Option<Subscription>,
}

pub struct DueItems {
    connection: Entity<Connection>,
    session: Option<SessionId>,
    round: Option<Round>,
    first_button: FocusHandle,
    next: FocusHandle,
}

impl DueItems {
    pub fn new(connection: Entity<Connection>, cx: &mut Context<DueItems>) -> DueItems {
        let stop = |cx: &mut Context<DueItems>| cx.focus_handle().tab_index(0).tab_stop(true);
        DueItems {
            connection,
            session: None,
            round: None,
            first_button: stop(cx),
            next: stop(cx),
        }
    }

    pub fn show(&mut self, session: Option<SessionId>, cx: &mut Context<DueItems>) {
        if self.session != session {
            self.session = session;
            self.round = None;
            cx.notify();
        }
    }

    pub fn follow(
        &mut self,
        window: &mut Window,
        cx: &mut Context<DueItems>,
    ) -> Option<FocusHandle> {
        let sessions = self.connection.read(cx).live_sessions();
        let live = self.session.as_ref().and_then(|own| sessions.session(own));
        let task = live.and_then(|live| live.info().task.as_ref());
        let due = task.filter(|task| what_shows(task) == Some(Shows::DueItems));
        let due = due.and_then(|task| {
            let items = task.learning.as_ref()?.due.clone()?;
            Some((task.task.clone(), items))
        });
        let Some((task, items)) = due else {
            self.round = None;
            return None;
        };
        if self.round.as_ref().is_some_and(|own| own.task == task) {
            return None;
        }
        self.round = Some(Round {
            task,
            items,
            place: 0,
            page: None,
            is_ending: false,
            trouble: None,
            _page: None,
        });
        self.opens(window, cx)
    }

    fn opens(&mut self, window: &mut Window, cx: &mut Context<DueItems>) -> Option<FocusHandle> {
        let round = self.round.as_ref()?;
        if round.items.get(round.place)?.was_too_hard {
            return Some(self.first_button.clone());
        }
        self.tries_it(window, cx)
    }

    fn tries_it(&mut self, window: &mut Window, cx: &mut Context<DueItems>) -> Option<FocusHandle> {
        let round = self.round.as_mut()?;
        let item = round.items.get(round.place)?.item.clone();
        let connection = self.connection.clone();
        let page = cx.new(|cx| PracticePage::with_only(item, connection, window, cx));
        round._page = Some(cx.observe_in(&page, window, |due, page, window, cx| {
            match page.read(cx).how_the_only_one_stands() {
                None => due.focuses(DueItems::tries_it, window, cx),
                Some(Stands::Answered(_) | Stands::Aside(_)) => due.next.focus(window, cx),
                Some(Stands::Open) => {}
            }
            cx.notify();
        }));
        let focus = page.focus_handle(cx);
        round.page = Some(page);
        cx.notify();
        Some(focus)
    }

    fn focuses(
        &mut self,
        opens: impl FnOnce(&mut DueItems, &mut Window, &mut Context<DueItems>) -> Option<FocusHandle>,
        window: &mut Window,
        cx: &mut Context<DueItems>,
    ) {
        if let Some(focus) = opens(self, window, cx) {
            focus.focus(window, cx);
        }
    }

    fn goes_to_the_next(&mut self, window: &mut Window, cx: &mut Context<DueItems>) {
        let Some(round) = self.round.as_mut().filter(|own| !own.is_ending) else {
            return;
        };
        if round.place + 1 >= round.items.len() {
            return self.ends(cx);
        }
        round.place += 1;
        round.page = None;
        round._page = None;
        self.focuses(DueItems::opens, window, cx);
        cx.notify();
    }

    fn ends(&mut self, cx: &mut Context<DueItems>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        let Some(round) = self.round.as_mut().filter(|own| !own.is_ending) else {
            return;
        };
        round.is_ending = true;
        round.trouble = None;
        let task = round.task.clone();
        let params = TaskDueParams {
            session,
            task: task.clone(),
        };
        let ending = self
            .connection
            .update(cx, |connection, cx| connection.end_due_items(params, cx));
        cx.notify();
        cx.spawn(async move |due, cx| {
            let Err(error) = ending.await else {
                return;
            };
            due.update(cx, |due, cx| {
                if let Some(round) = due.round.as_mut().filter(|own| own.task == task) {
                    round.is_ending = false;
                    round.trouble = Some(texts::couldnt_go_on(&error.to_string()));
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn head(&self, round: &Round, cx: &Context<DueItems>) -> Div {
        let palette = cx.palette();
        let dot = |at: usize| {
            let color = if at <= round.place {
                palette.tako_blue
            } else {
                palette.ice_strong
            };
            div()
                .w(px(DOT_WIDTH))
                .h(px(DOT_HEIGHT))
                .rounded(px(DOT_HEIGHT / 2.))
                .bg(hsla(color))
        };
        let skip = text_button(div().id("due-skip-the-rest"), texts::SKIP_THE_REST, cx)
            .debug_selector(|| "due-skip-the-rest".to_string())
            .flex()
            .gap(px(7.))
            .text_role(TextRole::Small, cx)
            .text_color(hsla(palette.muted))
            .child(texts::ESC)
            .child(texts::SKIP_THE_REST)
            .on_click(cx.listener(|due, _, _, cx| due.ends(cx)));
        div()
            .flex()
            .items_center()
            .child(question_title(texts::DUE_ITEM, cx))
            .child(
                div()
                    .ml(px(28.))
                    .mr(px(8.))
                    .flex()
                    .gap(px(4.))
                    .children((0..round.items.len()).map(dot)),
            )
            .child(
                div()
                    .flex_1()
                    .text_role(TextRole::Small, cx)
                    .text_color(hsla(palette.muted))
                    .child(crate::labels::flash_round::place(
                        round.place + 1,
                        round.items.len(),
                    )),
            )
            .child(skip)
    }

    fn next_button(&self, round: &Round, cx: &Context<DueItems>) -> Stateful<Div> {
        let kind = if round.is_ending {
            ButtonKind::Waiting
        } else {
            ButtonKind::Primary
        };
        button("due-next", texts::NEXT, kind, cx)
            .debug_selector(|| "due-next".to_string())
            .track_focus(&self.next)
            .on_click(cx.listener(|due, _, window, cx| due.goes_to_the_next(window, cx)))
    }

    fn was_too_hard(&self, round: &Round, cx: &Context<DueItems>) -> Div {
        let not_yet = button("due-not-yet", texts::NOT_YET, ButtonKind::Secondary, cx)
            .debug_selector(|| "due-not-yet".to_string())
            .on_click(cx.listener(|due, _, window, cx| due.goes_to_the_next(window, cx)));
        let try_it = button("due-try-it", texts::TRY_IT, ButtonKind::Primary, cx)
            .debug_selector(|| "due-try-it".to_string())
            .track_focus(&self.first_button)
            .on_click(cx.listener(|due, _, window, cx| {
                due.focuses(DueItems::tries_it, window, cx);
            }));
        let buttons = vec![not_yet.into_any_element(), try_it.into_any_element()];
        let text = div()
            .child(says(texts::TOO_HARD_BEFORE, cx))
            .children(trouble(round.trouble.as_ref(), cx));
        row(Ground::Ice, text, buttons, cx).debug_selector(|| "due-was-too-hard".to_string())
    }

    fn is_back(&self, comes_back: Option<&str>, round: &Round, cx: &Context<DueItems>) -> Div {
        let text = texts::back_in_practice(comes_back, today());
        let text = div()
            .child(says(text, cx))
            .children(trouble(round.trouble.as_ref(), cx));
        let next = self.next_button(round, cx).into_any_element();
        row(Ground::Ice, text, vec![next], cx).debug_selector(|| "due-is-back".to_string())
    }

    fn set_aside(&self, to: SetAside, round: &Round, cx: &Context<DueItems>) -> Div {
        let text = if to == SetAside::Flagged {
            practice::IS_FLAGGED
        } else {
            practice::WAITS_FOR_A_LEARNING_SESSION
        };
        let item = round.items.get(round.place);
        let has_changed = item.is_some_and(|own| own.item.has_changed);
        let undo = button("due-undo", practice::UNDO, ButtonKind::Secondary, cx)
            .debug_selector(|| "due-undo".to_string())
            .on_click(cx.listener(move |due, _, _, cx| {
                due.puts_aside(SetAside::Back { has_changed }, cx);
            }));
        let text = div()
            .child(says(text, cx))
            .children(trouble(round.trouble.as_ref(), cx));
        let buttons = vec![
            undo.into_any_element(),
            self.next_button(round, cx).into_any_element(),
        ];
        row(Ground::Ice, text, buttons, cx).debug_selector(|| "due-aside".to_string())
    }

    fn puts_aside(&self, to: SetAside, cx: &mut Context<DueItems>) {
        let page = self.round.as_ref().and_then(|own| own.page.clone());
        if let Some(page) = page {
            page.update(cx, |page, cx| page.set_the_only_one_aside(to, cx));
        }
    }

    fn actions(&self, cx: &Context<DueItems>) -> Div {
        let action = |id: &'static str, name: &'static str| {
            let hover = hsla(cx.palette().text);
            text_button(div().id(id), name, cx)
                .debug_selector(move || id.to_string())
                .hover(move |style| style.text_color(hover))
                .child(name)
        };
        let skip = action("due-skip", texts::SKIP)
            .on_click(cx.listener(|due, _, window, cx| due.goes_to_the_next(window, cx)));
        let too_hard = action("due-too-hard", practice::TOO_HARD)
            .on_click(cx.listener(|due, _, _, cx| due.puts_aside(SetAside::TooHard, cx)));
        let flag = action("due-flag", practice::FLAG)
            .on_click(cx.listener(|due, _, _, cx| due.puts_aside(SetAside::Flagged, cx)));
        div()
            .flex()
            .flex_none()
            .gap(px(14.))
            .children([skip, too_hard, flag])
    }

    fn what_comes_next(&self, round: &Round, page: &PracticePage, cx: &App) -> Option<Div> {
        let Some(Stands::Answered(result)) = page.how_the_only_one_stands() else {
            return None;
        };
        let was_too_hard = round.items.get(round.place)?.was_too_hard;
        let is_wrong = matches!(result.verdict, Verdict::Wrong { .. });
        let text = if was_too_hard && is_wrong {
            practice::WAITS_FOR_A_LEARNING_SESSION.to_string()
        } else {
            let day = result.comes_back.as_deref()?;
            practice::comes_back(day, today())?
        };
        Some(
            div()
                .mt(px(8.))
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(cx.palette().muted))
                .child(text),
        )
    }

    fn item(
        &self,
        round: &Round,
        page: &Entity<PracticePage>,
        window: &mut Window,
        cx: &mut Context<DueItems>,
    ) -> Div {
        let (body, source) = page.update(cx, |page, cx| {
            (
                page.the_only_one(window, cx),
                page.where_the_only_one_is_from(cx),
            )
        });
        let is_open = matches!(page.read(cx).how_the_only_one_stands(), Some(Stands::Open));
        let end: AnyElement = if is_open {
            self.actions(cx).into_any_element()
        } else {
            self.next_button(round, cx).into_any_element()
        };
        let foot = div()
            .mt(px(10.))
            .flex()
            .items_center()
            .justify_between()
            .min_h(px(28.))
            .gap(px(6.))
            .text_role(TextRole::Small, cx)
            .text_color(hsla(cx.palette().muted))
            .children(source)
            .child(end);
        question_card_on_its_own(cx)
            .debug_selector(|| "due-item".to_string())
            .child(self.head(round, cx))
            .children(body)
            .children(self.what_comes_next(round, page.read(cx), cx))
            .children(trouble(round.trouble.as_ref(), cx))
            .child(foot)
    }
}

impl Render for DueItems {
    fn render(&mut self, window: &mut Window, cx: &mut Context<DueItems>) -> impl IntoElement {
        let Some(round) = &self.round else {
            return div().into_any_element();
        };
        let is_from_before = round
            .items
            .get(round.place)
            .is_some_and(|own| own.was_too_hard);
        let card = match &round.page {
            None => self.was_too_hard(round, cx),
            Some(page) => {
                let page = page.clone();
                match page.read(cx).how_the_only_one_stands() {
                    Some(Stands::Aside(to)) => self.set_aside(to, round, cx),
                    Some(Stands::Answered(result))
                        if is_from_before && result.verdict == Verdict::Right =>
                    {
                        let day = result.comes_back.clone();
                        self.is_back(day.as_deref(), round, cx)
                    }
                    _ => self.item(round, &page, window, cx),
                }
            }
        };
        card.key_context(KEY_CONTEXT)
            .on_action(cx.listener(|due, _: &SkipTheRest, _, cx| due.ends(cx)))
            .on_action(cx.listener(|due, _: &ClosePopover, _, cx| due.ends(cx)))
            .on_action(cx.listener(|due, _: &Escape, _, cx| due.ends(cx)))
            .into_any_element()
    }
}
