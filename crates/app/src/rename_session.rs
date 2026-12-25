use gpui::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, InteractiveElement, IntoElement,
    ParentElement, Render, Styled, Subscription, Window, div, px,
};
use gpui_component::input::{Enter, Escape, Input, InputEvent, InputState};
use tako_protocol::types::{SessionId, SessionSummary, SessionTitle, TitleFrom};

use crate::connection::Connection;
use crate::labels;
use crate::sessions;
use crate::sidebar::folder_chips;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

struct TitleEdit {
    session: SessionId,
    input: Entity<InputState>,
    title_before: String,
    is_saving: bool,
    trouble: Option<String>,
    focus_before: Option<FocusHandle>,
    _events: Subscription,
}

impl TitleEdit {
    fn typed(&self, cx: &App) -> String {
        self.input.read(cx).value().to_string()
    }

    fn has_a_new_title(&self, cx: &App) -> bool {
        self.typed(cx) != self.title_before
    }
}

pub struct RenameSession {
    connection: Entity<Connection>,
    edit: Option<TitleEdit>,
    _subscription: Subscription,
}

impl RenameSession {
    pub fn new(connection: Entity<Connection>, cx: &mut Context<RenameSession>) -> RenameSession {
        let subscription = cx.observe(&connection, |rename, _, cx| rename.follow_sessions(cx));
        RenameSession {
            connection,
            edit: None,
            _subscription: subscription,
        }
    }

    pub fn is_renaming(&self, session: &SessionId) -> bool {
        self.edit
            .as_ref()
            .is_some_and(|edit| &edit.session == session)
    }

    pub fn open(
        &mut self,
        session: &SessionId,
        window: &mut Window,
        cx: &mut Context<RenameSession>,
    ) {
        let Some(summary) = self.connection.read(cx).session(session).cloned() else {
            return;
        };
        let title = sessions::exact_title(&summary);
        let focus_before = window.focused(cx);
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(title.clone())
                .placeholder(sessions::title_without_yours(&summary))
        });
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.set_selected_range(0..title.len(), cx);
        });
        let events = cx.subscribe_in(&input, window, |rename, _, event, _, cx| match event {
            InputEvent::Change => rename.typed(cx),
            InputEvent::Blur => rename.left_the_field(cx),
            _ => {}
        });
        self.edit = Some(TitleEdit {
            session: session.clone(),
            input,
            title_before: title,
            is_saving: false,
            trouble: None,
            focus_before,
            _events: events,
        });
        cx.notify();
    }

    fn follow_sessions(&mut self, cx: &mut Context<RenameSession>) {
        let connection = self.connection.read(cx);
        let is_gone = |edit: &TitleEdit| connection.session(&edit.session).is_none();
        if self.edit.as_ref().is_some_and(is_gone) {
            self.edit = None;
        }
        cx.notify();
    }

    fn typed(&mut self, cx: &mut Context<RenameSession>) {
        if let Some(edit) = &mut self.edit {
            edit.trouble = None;
        }
        cx.notify();
    }

    fn left_the_field(&mut self, cx: &mut Context<RenameSession>) {
        if let Some(edit) = &self.edit
            && !edit.has_a_new_title(cx)
        {
            self.edit = None;
            cx.notify();
        }
    }

    fn cancel(&mut self, _: &Escape, window: &mut Window, cx: &mut Context<RenameSession>) {
        self.close(window, cx);
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<RenameSession>) {
        let edit = self.edit.take();
        if let Some(focus) = edit.and_then(|edit| edit.focus_before) {
            focus.focus(window, cx);
        }
        cx.notify();
    }

    fn enter(&mut self, _: &Enter, window: &mut Window, cx: &mut Context<RenameSession>) {
        self.save(window, cx);
    }

    #[cfg(test)]
    pub fn type_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<RenameSession>) {
        if let Some(edit) = &self.edit {
            let text = text.to_string();
            edit.input
                .update(cx, |input, cx| input.set_value(text, window, cx));
        }
    }

    pub fn save(&mut self, window: &mut Window, cx: &mut Context<RenameSession>) {
        let Some(edit) = &mut self.edit else {
            return;
        };
        if edit.is_saving {
            return;
        }
        if !edit.has_a_new_title(cx) {
            self.close(window, cx);
            return;
        }
        edit.is_saving = true;
        edit.trouble = None;
        let (session, title) = (edit.session.clone(), edit.typed(cx));
        let field = edit.input.entity_id();
        let saving = self.connection.update(cx, |connection, cx| {
            connection.rename_session(session, title, cx)
        });
        cx.spawn_in(window, async move |this, cx| {
            let saved = saving.await;
            this.update_in(cx, |rename, window, cx| {
                let Some(edit) = &mut rename.edit else {
                    return;
                };
                if edit.input.entity_id() != field {
                    return;
                }
                match saved {
                    Ok(_) => rename.close(window, cx),
                    Err(error) => {
                        edit.is_saving = false;
                        edit.trouble = Some(labels::title_not_saved(&error));
                        cx.notify();
                    }
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn row(
        &self,
        edit: &TitleEdit,
        summary: &SessionSummary,
        cx: &Context<RenameSession>,
    ) -> AnyElement {
        let palette = cx.palette();
        let border = match edit.trouble {
            Some(_) => palette.error_border,
            None => palette.active,
        };
        let text_role = if edit.typed(cx).is_empty() {
            TextRole::Body
        } else {
            TextRole::Label
        };
        let field = div()
            .debug_selector(|| "session-title-field".to_string())
            .flex()
            .flex_none()
            .items_center()
            .h(px(27.))
            .px(px(7.))
            .rounded(px(6.))
            .border_1()
            .border_color(hsla(border))
            .bg(hsla(palette.background))
            .child(
                Input::new(&edit.input)
                    .appearance(false)
                    .p_0()
                    .text_role(text_role, cx),
            );
        let trouble = edit.trouble.clone().map(|trouble| {
            div()
                .debug_selector(|| "session-title-trouble".to_string())
                .text_role(TextRole::Small, cx)
                .text_color(hsla(palette.error))
                .child(trouble)
        });
        let enter = enter_hint(edit, &summary.title, cx);
        div()
            .debug_selector(|| "rename-session-row".to_string())
            .on_action(cx.listener(RenameSession::enter))
            .on_action(cx.listener(RenameSession::cancel))
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(5.))
            .p(px(1.))
            .pb(px(8.))
            .rounded(px(6.))
            .bg(hsla(palette.nav_highlight))
            .child(field)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(5.))
                    .px(px(7.))
                    .children(folder_chips(summary, cx))
                    .children(trouble)
                    .child(hints(enter, cx)),
            )
            .into_any_element()
    }
}

fn enter_hint(edit: &TitleEdit, title: &SessionTitle, cx: &App) -> &'static str {
    let is_empty = edit.typed(cx).trim().is_empty();
    let has_a_prompt = title
        .given
        .as_ref()
        .is_some_and(|given| given.from == TitleFrom::Prompt);
    if edit.trouble.is_some() {
        labels::TRY_AGAIN_HINT
    } else if is_empty && has_a_prompt {
        labels::USE_YOUR_PROMPT_HINT
    } else {
        labels::SAVE_HINT
    }
}

fn hints(enter: &'static str, cx: &App) -> impl IntoElement {
    div()
        .debug_selector(move || enter.to_string())
        .flex()
        .gap_3()
        .text_role(TextRole::Small, cx)
        .text_color(hsla(cx.palette().muted))
        .child(enter)
        .child(labels::ESC_CANCEL_HINT)
}

impl Render for RenameSession {
    fn render(&mut self, _: &mut Window, cx: &mut Context<RenameSession>) -> impl IntoElement {
        let row = self.edit.as_ref().and_then(|edit| {
            let summary = self.connection.read(cx).session(&edit.session)?.clone();
            Some(self.row(edit, &summary, cx))
        });
        div().children(row)
    }
}
