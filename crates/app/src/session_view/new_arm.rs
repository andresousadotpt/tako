use gpui::{
    AnyElement, Bounds, Context, Div, InteractiveElement, IntoElement, ParentElement, Pixels,
    Styled, Window, div, px,
};
use tako_protocol::session::SessionInfo;

use super::{SessionView, Target};
use crate::labels;
use crate::main_area;
use crate::message_card;
use crate::new_session::layout;
use crate::parts::error_line::ASK_AN_AGENT;

const BELOW_THE_COMPOSER: Pixels = px(32.);
const ABOVE_THE_ASK_TITLE: Pixels = px(40.);
const BELOW_THE_REMOVED_NOTE: Pixels = px(9.);

struct Page {
    title: &'static str,
    subtitle: String,
    width: Pixels,
    gap: Pixels,
}

impl Page {
    fn ask() -> Page {
        Page {
            title: ASK_AN_AGENT,
            subtitle: labels::ASK_SUBTITLE.to_string(),
            width: px(message_card::WIDTH),
            gap: px(17.),
        }
    }

    fn new_arm(subtitle: String) -> Page {
        Page {
            title: labels::WHAT_ARE_WE_WORKING_ON,
            subtitle,
            width: px(layout::WIDTH),
            gap: px(24.),
        }
    }
}

impl SessionView {
    pub(super) fn new_arm_layout(
        &mut self,
        info: &SessionInfo,
        target: &Target,
        window: &mut Window,
        cx: &mut Context<SessionView>,
    ) -> AnyElement {
        let asks = self.first_message(target, cx).is_some();
        if let Some(pick) = self.shown_pick(cx).filter(|_| info.arms.is_empty()) {
            return SessionView::pick_in_an_empty_session(pick)
                .debug_selector(|| "new-arm-state".to_string())
                .into_any_element();
        }
        let composer = self.pick_or_composer(target, window, cx);
        let state = if asks {
            self.ask_page(target, composer, cx)
        } else if info.arms.is_empty() {
            layout::title_and_composer(first_arm_subtitle(info), composer, cx)
        } else {
            self.page_with_arms(next_arm_subtitle(info), composer, cx)
        };
        state
            .debug_selector(|| "new-arm-state".to_string())
            .into_any_element()
    }

    fn page_with_arms(
        &self,
        subtitle: String,
        composer: AnyElement,
        cx: &mut Context<SessionView>,
    ) -> Div {
        full_page().justify_center().p_8().child(
            self.page_content(Page::new_arm(subtitle), cx)
                .child(composer),
        )
    }

    fn ask_page(
        &self,
        target: &Target,
        composer: AnyElement,
        cx: &mut Context<SessionView>,
    ) -> Div {
        let removed_note = self
            .first_message(target, cx)
            .and_then(|message| message_card::removed_note(message, cx));
        let note_and_composer = div()
            .flex()
            .flex_col()
            .min_h_0()
            .gap(BELOW_THE_REMOVED_NOTE)
            .w_full()
            .children(removed_note.map(|note| div().flex().child(note)))
            .child(composer);
        let content = self
            .page_content(Page::ask(), cx)
            .min_h_0()
            .child(note_and_composer);
        full_page()
            .relative()
            .pt(ABOVE_THE_ASK_TITLE)
            .pb(BELOW_THE_COMPOSER)
            .px_8()
            .child(content)
            .child(div().absolute().top_0().bottom(BELOW_THE_COMPOSER))
            .on_children_prepainted(fit_the_message_card(cx))
    }

    fn page_content(&self, page: Page, cx: &mut Context<SessionView>) -> Div {
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(page.gap)
            .w_full()
            .max_w(page.width)
            .child(main_area::hero(page.title, page.subtitle, cx))
            .children(self.arms_row(cx.entity().downgrade(), cx))
    }
}

fn full_page() -> Div {
    div().flex().flex_col().flex_1().min_h_0().items_center()
}

fn first_arm_subtitle(info: &SessionInfo) -> String {
    if info.folders.is_empty() {
        labels::NO_FOLDER_YET.to_string()
    } else {
        labels::new_session_folders(&folder_names(info))
    }
}

fn next_arm_subtitle(info: &SessionInfo) -> String {
    if info.folders.is_empty() {
        labels::NO_FOLDERS_YET.to_string()
    } else {
        labels::session_folders(&folder_names(info))
    }
}

fn folder_names(info: &SessionInfo) -> Vec<String> {
    info.your_folders()
        .filter_map(|folder| folder.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .collect()
}

fn fit_the_message_card(
    cx: &mut Context<SessionView>,
) -> impl Fn(Vec<Bounds<Pixels>>, &mut Window, &mut gpui::App) + 'static {
    let view = cx.entity().downgrade();
    move |children, _, cx| {
        let [content, room] = children.as_slice() else {
            return;
        };
        let room_below = room.bottom() - content.bottom();
        view.update(cx, |view, cx| view.fit_message_card(room_below, cx))
            .ok();
    }
}
