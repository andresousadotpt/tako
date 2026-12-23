use std::collections::BTreeMap;
use std::path::PathBuf;

use gpui::{
    AnyElement, App, BoxShadow, Context, Div, ElementId, Entity, Hsla, InteractiveElement,
    IntoElement, ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Window,
    div, point, px,
};
use tako_protocol::trust::{RepoTrustFile, RepoTrustFileParams};

use super::file_box::{Opened, file_box};
use super::question::{File, Group, Question};
use crate::connection::Connection;
use crate::labels;
use crate::parts::button::{ButtonKind, button};
use crate::parts::dialog::title_line;
use crate::parts::raised::raised;
use crate::session_view::THREAD_WIDTH;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const SHADOW_OPACITY: f32 = 0.18;

type FileKey = (String, PathBuf);

pub struct TrustPrompt {
    connection: Entity<Connection>,
    question: Option<Question>,
    opened: BTreeMap<FileKey, Opened>,
}

impl TrustPrompt {
    pub fn new(connection: Entity<Connection>) -> TrustPrompt {
        TrustPrompt {
            connection,
            question: None,
            opened: BTreeMap::new(),
        }
    }

    pub fn ask(&mut self, question: Option<Question>, cx: &mut Context<TrustPrompt>) {
        if self.question == question {
            return;
        }
        let version = |question: &Option<Question>| {
            let question = question.as_ref()?;
            Some((question.place(), question.report().digest.clone()))
        };
        if version(&self.question) != version(&question) {
            self.opened.clear();
        }
        self.question = question;
        cx.notify();
    }

    pub fn trust(&mut self, cx: &mut Context<TrustPrompt>) {
        let Some(question) = &self.question else {
            return;
        };
        let (place, starts_the_arm) = (question.place(), question.starts_an_arm());
        self.connection.update(cx, |connection, cx| {
            connection.trust(place, starts_the_arm, cx)
        });
    }

    pub fn put_off(&mut self, cx: &mut Context<TrustPrompt>) {
        let Some(question) = &self.question else {
            return;
        };
        let place = question.place();
        self.connection
            .update(cx, |connection, cx| connection.put_off_trust(&place, cx));
    }

    pub fn toggle_file(&mut self, file: FileKey, cx: &mut Context<TrustPrompt>) {
        if self.opened.remove(&file).is_some() {
            cx.notify();
            return;
        }
        let Some(question) = &self.question else {
            return;
        };
        let wanted = RepoTrustFileParams {
            place: question.place(),
            path: file.1.clone(),
            digest: question.report().digest.clone(),
        };
        let loading = self.connection.update(cx, |connection, cx| {
            connection.load_trust_file(wanted.clone(), cx)
        });
        cx.spawn(async move |prompt, cx| {
            let loaded = loading.await;
            prompt
                .update(cx, |prompt, cx| match loaded {
                    Ok(loaded) => prompt.open(file, &wanted, &loaded, cx),
                    Err(_) => prompt
                        .connection
                        .update(cx, |connection, cx| connection.load_trust(wanted.place, cx)),
                })
                .ok();
        })
        .detach();
    }

    fn open(
        &mut self,
        file: FileKey,
        wanted: &RepoTrustFileParams,
        loaded: &RepoTrustFile,
        cx: &mut Context<TrustPrompt>,
    ) {
        let still_shown = self.question.as_ref().is_some_and(|question| {
            question.place() == wanted.place && question.report().digest == wanted.digest
        });
        if still_shown {
            let lines = loaded.runs.iter().flat_map(|run| run.lines()).collect();
            self.opened.insert(file, Opened::new(lines));
            cx.notify();
        }
    }

    #[cfg(test)]
    pub fn question(&self) -> Option<&Question> {
        self.question.as_ref()
    }

    #[cfg(test)]
    pub fn opened(&self, path: &str) -> Option<&Opened> {
        self.opened
            .iter()
            .find(|((_, opened), _)| opened == &PathBuf::from(path))
            .map(|(_, opened)| opened)
    }

    fn group(&self, group: Group, cx: &Context<TrustPrompt>) -> Vec<AnyElement> {
        let heading = div()
            .text_role(TextRole::Button, cx)
            .text_color(hsla(cx.palette().text))
            .child(group.heading.clone())
            .into_any_element();
        let boxes = group
            .files
            .iter()
            .map(|file| self.file(&group.heading, file, cx).into_any_element());
        std::iter::once(heading).chain(boxes).collect()
    }

    fn file(&self, heading: &str, file: &File, cx: &Context<TrustPrompt>) -> Div {
        let key = (heading.to_string(), file.path.clone());
        let id = SharedString::from(format!("{heading}: {}", file.path.display()));
        let opened = self.opened.get(&key);
        let prompt = cx.weak_entity();
        let toggle = move |cx: &mut App| {
            let key = key.clone();
            prompt
                .update(cx, |prompt, cx| prompt.toggle_file(key, cx))
                .ok();
        };
        file_box(file, opened, ElementId::from(id), toggle, cx)
    }

    fn buttons(&self, question: &Question, cx: &Context<TrustPrompt>) -> Div {
        div()
            .flex()
            .items_center()
            .justify_end()
            .gap_2()
            .child(
                button(
                    "trust-button",
                    question.trust_label(),
                    ButtonKind::Secondary,
                    cx,
                )
                .debug_selector(|| "trust-button".to_string())
                .on_click(cx.listener(|prompt, _, _, cx| prompt.trust(cx))),
            )
            .child(
                button("not-now-button", labels::NOT_NOW, ButtonKind::Primary, cx)
                    .py(px(7.))
                    .debug_selector(|| "not-now-button".to_string())
                    .on_click(cx.listener(|prompt, _, _, cx| prompt.put_off(cx))),
            )
    }
}

impl Render for TrustPrompt {
    fn render(&mut self, _: &mut Window, cx: &mut Context<TrustPrompt>) -> impl IntoElement {
        let Some(question) = self.question.clone() else {
            return div().into_any_element();
        };
        let palette = cx.palette();
        raised(12., cx)
            .id("trust-prompt")
            .debug_selector(|| "trust-prompt".to_string())
            .shadow(vec![BoxShadow {
                color: Hsla::black().opacity(palette.shadow_alpha.max(SHADOW_OPACITY)),
                offset: point(px(0.), px(12.)),
                blur_radius: px(40.),
                spread_radius: px(0.),
                inset: false,
            }])
            .flex_col()
            .flex_none()
            .gap_3()
            .w_full()
            .max_w(px(THREAD_WIDTH))
            .px_5()
            .pt(px(18.))
            .pb_4()
            .child(title(&question, cx))
            .child(
                div()
                    .text_role(TextRole::Body, cx)
                    .line_height(px(19.))
                    .text_color(hsla(palette.text_soft))
                    .child(question.body()),
            )
            .children(question.reload_notice().map(|text| reload_notice(text, cx)))
            .children(
                question
                    .groups()
                    .into_iter()
                    .flat_map(|group| self.group(group, cx)),
            )
            .child(
                div()
                    .text_role(TextRole::Detail, cx)
                    .line_height(px(18.))
                    .text_color(hsla(palette.muted))
                    .child(question.detail()),
            )
            .child(self.buttons(&question, cx))
            .into_any_element()
    }
}

fn title(question: &Question, cx: &App) -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(title_line(cx).flex_1().min_w_0().child(question.title()))
        .children(question.progress().map(|progress| {
            div()
                .debug_selector(|| "trust-progress".to_string())
                .flex_none()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(cx.palette().muted))
                .child(progress)
        }))
}

fn reload_notice(text: String, cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .debug_selector(|| "trust-reload-notice".to_string())
        .px_3()
        .py(px(10.))
        .rounded(px(6.))
        .bg(hsla(palette.soon_badge))
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(palette.text))
        .child(text)
}
