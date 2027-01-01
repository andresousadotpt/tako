use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement,
    Styled, Window, div,
};
use tako_protocol::blank::{Blank, BlankState};
use tako_terminal::visible;

use crate::labels::{blank as texts, explain};
use crate::parts::button::NamedButton;
use crate::parts::question_card::{Ended, ended};
use crate::transcript_view::muted;

pub fn is_in_the_thread(blank: &Blank) -> bool {
    match &blank.state {
        BlankState::Open | BlankState::HandedBack => true,
        BlankState::Done { check } => check.is_some(),
        BlankState::New | BlankState::Refused | BlankState::NotChecked => false,
    }
}

pub fn is_in_the_lesson(blank: &Blank) -> bool {
    !matches!(blank.state, BlankState::New | BlankState::Refused)
}

pub fn still_yours(
    text: String,
    show_it: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    div()
        .id("blank-still-yours")
        .button_named(text.clone())
        .debug_selector(|| "blank-still-yours".to_string())
        .cursor_pointer()
        .hover(|line| line.underline())
        .on_click(move |_, window, cx| show_it(window, cx))
        .child(muted(text, cx))
        .into_any_element()
}

pub fn how_it_ended(blank: &Blank, link: Option<AnyElement>, cx: &App) -> Option<AnyElement> {
    let (is_right, text, detail) = match &blank.state {
        BlankState::HandedBack => (
            false,
            texts::writes_it(&blank.by.name, blank.identifier()),
            Some(explain::IT_WAITS.into_any_element()),
        ),
        BlankState::Done { check: Some(check) } => {
            let why = visible(&check.why);
            let text = match check.is_right {
                true => explain::right(&why),
                false => texts::almost(&why),
            };
            (check.is_right, text, link)
        }
        BlankState::New
        | BlankState::Refused
        | BlankState::Open
        | BlankState::NotChecked
        | BlankState::Done { .. } => return None,
    };
    let row = ended(
        Ended {
            is_right,
            text,
            detail,
        },
        cx,
    );
    Some(
        row.debug_selector(|| "blank-ended".to_string())
            .into_any_element(),
    )
}
