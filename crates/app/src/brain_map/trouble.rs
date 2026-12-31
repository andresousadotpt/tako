use gpui::{
    Context, Div, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled, div, px,
};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use tako_protocol::ask::{ErrorSource, ShownError};
use tako_terminal::visible;

use super::BrainMap;
use crate::labels::brain_map as labels;
use crate::labels::in_your_time;
use crate::parts::button::{ButtonKind, button};
use crate::parts::error_line::ASK_AN_AGENT;
use crate::repos_page::labels::TRY_AGAIN;
use crate::session_view::AskAnAgent;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Cant {
    Save,
    Count,
    Draw,
}

impl Cant {
    const fn title(self) -> &'static str {
        match self {
            Cant::Save => labels::CANT_SAVE,
            Cant::Count => labels::CANT_COUNT,
            Cant::Draw => labels::CANT_DRAW,
        }
    }

    const fn id(self) -> &'static str {
        match self {
            Cant::Save => "cant-save",
            Cant::Count => "cant-count",
            Cant::Draw => "cant-draw",
        }
    }
}

impl BrainMap {
    pub(super) fn trouble(&self, trouble: Cant, why: &str, cx: &Context<BrainMap>) -> Div {
        let palette = cx.palette();
        let (fill, title, text) = match trouble {
            Cant::Draw => (palette.background, palette.error, palette.muted),
            Cant::Save | Cant::Count => (palette.soon_box, palette.soon, palette.soon),
        };
        let says = match trouble {
            Cant::Save => labels::why_it_cant_save(why),
            Cant::Count | Cant::Draw => why.trim().to_string(),
        };
        let again = (trouble != Cant::Save).then(|| {
            button("read-the-map-again", TRY_AGAIN, ButtonKind::Primary, cx)
                .debug_selector(|| "read-the-map-again".to_string())
                .on_click(cx.listener(|page, _, _, cx| page.read_again(cx)))
        });
        let output = why.to_string();
        let ask = button("ask-about-the-map", ASK_AN_AGENT, ButtonKind::Secondary, cx)
            .debug_selector(|| "ask-about-the-map".to_string())
            .on_click(cx.listener(move |page, _, _, cx| page.ask_about(trouble, &output, cx)));
        let cant_ask = self
            .ask_error
            .as_ref()
            .map(|(_, reason)| div().text_color(hsla(palette.error)).child(visible(reason)));
        div()
            .debug_selector(move || trouble.id().to_string())
            .flex()
            .flex_none()
            .items_center()
            .gap(px(16.))
            .px(px(14.))
            .py(px(7.))
            .rounded(px(8.))
            .border_1()
            .border_color(hsla(palette.border))
            .bg(hsla(fill))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(3.))
                    .text_role(TextRole::Detail, cx)
                    .text_color(hsla(text))
                    .child(
                        div()
                            .text_role(TextRole::Label, cx)
                            .text_color(hsla(title))
                            .child(trouble.title()),
                    )
                    .child(visible(&says))
                    .children(cant_ask),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .gap(px(8.))
                    .child(ask)
                    .children(again),
            )
    }

    fn ask_about(&self, trouble: Cant, why: &str, cx: &mut Context<BrainMap>) {
        let repo = self.shown_repo().cloned();
        let folder = repo.as_ref().and_then(|repo| self.folder_of(repo, cx));
        cx.emit(AskAnAgent {
            source: ErrorSource::BrainMap { repo },
            shown: ShownError {
                message: trouble.title().to_string(),
                output: why.to_string(),
                at: in_your_time(&Timestamp::now().to_string(), &TimeZone::system()),
            },
            folder,
        });
    }
}
