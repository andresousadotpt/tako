use std::path::{Path, PathBuf};

use gpui::{
    Context, Div, EventEmitter, InteractiveElement, StatefulInteractiveElement, Styled, px,
};
use tako_protocol::types::SessionId;

use super::{ArmsPage, labels};
use crate::labels::REVIEW;
use crate::parts::banner::{Banner, Tone, banner};
use crate::parts::button::{ButtonKind, button};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewTheRepo {
    pub session: SessionId,
    pub folder: PathBuf,
}

impl EventEmitter<ReviewTheRepo> for ArmsPage {}

impl ArmsPage {
    pub(super) fn is_off_until_you_trust_it(&self, folder: &Path) -> bool {
        self.arms.not_trusted.iter().any(|off| off == folder)
    }

    pub(super) fn trust_bar(&self, folder: Option<&Path>, cx: &Context<ArmsPage>) -> Option<Div> {
        let folder = folder.filter(|folder| self.is_off_until_you_trust_it(folder))?;
        let shown = Banner {
            tone: Tone::Question,
            title: labels::config_is_off(&self.name_of(folder, cx)).into(),
            detail: labels::OWN_ARMS_ARE_LEFT_OUT.into(),
            ask_error: None,
        };
        let review = self.session_with(folder, cx).map(|session| {
            let asked = ReviewTheRepo {
                session,
                folder: folder.to_path_buf(),
            };
            button("review-the-repo", REVIEW, ButtonKind::Primary, cx)
                .debug_selector(|| "review-the-repo".to_string())
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(asked.clone())))
        });
        let bar = banner(shown, review.into_iter().collect(), cx)
            .debug_selector(|| "repo-not-trusted".to_string())
            .border_b_0()
            .rounded(px(8.));
        Some(bar)
    }

    fn session_with(&self, folder: &Path, cx: &Context<ArmsPage>) -> Option<SessionId> {
        let connection = self.connection.read(cx);
        let came_from = self
            .live_session(cx)
            .and_then(|session| connection.session(&session));
        came_from
            .into_iter()
            .chain(connection.sessions())
            .find(|session| session.folders.iter().any(|own| own == folder))
            .map(|session| session.session.clone())
    }
}
