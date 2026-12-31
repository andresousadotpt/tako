use std::sync::atomic::Ordering;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, ClickEvent, Context, Div, InteractiveElement, IntoElement, ParentElement,
    Render, SharedString, Stateful, StatefulInteractiveElement, Styled, Window, canvas, div, px,
};
use gpui_component::input::{Editor, Escape};

use super::disk::LINE_HEIGHT;
use super::marks::Mark;
use super::reading::{end_of_the_line_at, note_text_to_press};
use super::{Conflict, NoteText, OpenNote, Read, SaveState};
use crate::actions::SaveFile;
use crate::labels::notes as labels;
use crate::parts::banner::{Banner, Tone, banner};
use crate::parts::button::{ButtonKind, NamedButton, button, is_a_stop_for_tab};
use crate::parts::repo_badge::name_of_repo;
use crate::session_view::is_narrow;
use crate::settings_page::labels::library::SHOW_IN_FINDER;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub const KEY_CONTEXT: &str = "OpenNote";
const SIDE: f32 = 14.;
const TEXT_SIDE: f32 = 40.;
const TEXT_SIDE_WHEN_NARROW: f32 = 31.;
const TEXT_TOP: f32 = 28.;
const MOVED_TOO_FAR_FOR_A_CLICK: f32 = 4.;
const SIDE_OF_THE_EDITOR: f32 = 12.;
const PRESSED: f32 = 0.12;
const DOT: &str = " · ";

struct Place {
    text: SharedString,
    state: Option<String>,
    role: TextRole,
    is_error: bool,
}

impl Render for OpenNote {
    fn render(&mut self, window: &mut Window, cx: &mut Context<OpenNote>) -> impl IntoElement {
        self.go_on_writing_when_the_focus_is_back(window, cx);
        let palette = cx.palette();
        let note = div()
            .debug_selector(|| "note-pane".to_string())
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|note, _: &SaveFile, _, cx| note.save(cx).detach()))
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .rounded(px(10.))
            .border_1()
            .border_color(hsla(palette.border))
            .overflow_hidden();
        match &self.read {
            Read::NotYet => note,
            Read::CantOpen(file) => {
                let row = self.row.as_ref();
                let error = row.and_then(|row| row.error.as_ref());
                let why = match error.filter(|_| row.is_some_and(|row| !row.opens())) {
                    Some(error) => labels::why_it_doesnt_open(Some(error), file.size),
                    None => labels::why_the_file_doesnt_open(file),
                };
                note.child(self.cant_open(why, cx))
            }
            Read::Text(text) => {
                if let Some(compare) = &text.compare {
                    return note
                        .child(self.compare_head(cx))
                        .child(compare.render(labels::ON_DISK.into(), cx));
                }
                let body = if text.is_writing {
                    self.writing(text, window, cx).into_any_element()
                } else {
                    self.reading(text, window, cx).into_any_element()
                };
                note.child(self.toolbar(text, cx))
                    .children(self.conflict_banner(text, cx))
                    .children(self.cant_change_line(cx))
                    .children(self.broken_fields(cx))
                    .child(body)
                    .child(self.footer(text, window, cx))
            }
        }
    }
}

impl Mark {
    const fn id(self) -> &'static str {
        match self {
            Mark::Heading1 => "mark-heading-1",
            Mark::Heading2 => "mark-heading-2",
            Mark::Bold => "mark-bold",
            Mark::Italic => "mark-italic",
            Mark::Bullet => "mark-bullet",
            Mark::Number => "mark-number",
            Mark::CheckBox => "mark-check-box",
            Mark::Link => "mark-link",
            Mark::Code => "mark-code",
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Mark::Heading1 => "Heading 1",
            Mark::Heading2 => "Heading 2",
            Mark::Bold => "Bold",
            Mark::Italic => "Italic",
            Mark::Bullet => "List",
            Mark::Number => "Numbered list",
            Mark::CheckBox => "Check box",
            Mark::Link => "Link to a page",
            Mark::Code => "Code",
        }
    }

    const fn sign(self) -> &'static str {
        match self {
            Mark::Heading1 => "H1",
            Mark::Heading2 => "H2",
            Mark::Bold => "B",
            Mark::Italic => "I",
            Mark::Bullet => "•",
            Mark::Number => "1.",
            Mark::CheckBox => "",
            Mark::Link => "Link",
            Mark::Code => "</>",
        }
    }
}

fn text_side(window: &Window) -> f32 {
    if is_narrow(window) {
        TEXT_SIDE_WHEN_NARROW
    } else {
        TEXT_SIDE
    }
}

impl OpenNote {
    fn toolbar(&self, text: &NoteText, cx: &Context<OpenNote>) -> Div {
        let can_mark = self.can_link() && self.can_write();
        let (now, selected) = if text.is_writing {
            let state = text.state.read(cx);
            (state.text().to_string(), state.selected_range())
        } else {
            (String::new(), 0..0)
        };
        let marks = Mark::ALL.map(|mark| {
            let is_on = text.is_writing && can_mark && mark.is_on(&now, &selected);
            self.mark_button(mark, is_on, can_mark, cx)
        });
        div()
            .debug_selector(|| "note-toolbar".to_string())
            .flex()
            .flex_none()
            .items_center()
            .gap(px(12.))
            .min_h(px(46.))
            .pl(px(7.))
            .pr(px(SIDE))
            .py(px(7.))
            .border_b_1()
            .border_color(hsla(cx.palette().border))
            .child(div().flex().flex_none().gap(px(1.)).children(marks))
            .child(self.links_row(cx))
    }

    fn mark_button(
        &self,
        mark: Mark,
        is_on: bool,
        can_mark: bool,
        cx: &Context<OpenNote>,
    ) -> Stateful<Div> {
        let palette = cx.palette();
        let color = if can_mark {
            palette.text_soft
        } else {
            palette.faint
        };
        let (hover, active) = (hsla(palette.fill), hsla(palette.active));
        let square = (mark == Mark::CheckBox).then(|| {
            div()
                .size(px(11.))
                .rounded(px(2.))
                .border_1()
                .border_color(hsla(color))
        });
        let shown = div()
            .id(mark.id())
            .button_named(mark.name())
            .debug_selector(move || mark.id().to_string())
            .aria_selected(is_on)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .h(px(26.))
            .min_w(px(26.))
            .px(px(7.))
            .rounded(px(5.))
            .border_1()
            .border_color(gpui::transparent_black())
            .text_role(TextRole::Detail, cx)
            .when(mark == Mark::Bold, |own| {
                own.text_role(TextRole::Button, cx)
            })
            .when(mark == Mark::Italic, |own| own.italic())
            .text_color(hsla(color))
            .when(is_on, |own| {
                own.bg(hsla(palette.active).opacity(PRESSED))
                    .text_color(hsla(palette.tako_blue_text))
            })
            .children(square)
            .child(mark.sign());
        if !can_mark {
            return shown;
        }
        is_a_stop_for_tab(shown)
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .focus_visible(move |style| style.border_color(active))
            .on_click(cx.listener(move |note, _, window, cx| note.press(mark, window, cx)))
    }

    fn writing(&self, text: &NoteText, window: &Window, cx: &Context<OpenNote>) -> Div {
        let role = if text.is_the_whole_file {
            TextRole::Mono
        } else {
            TextRole::Message
        };
        let editor = Editor::new(&text.state)
            .aria_label(labels::TEXT_OF_THE_NOTE)
            .readonly(!self.can_write())
            .appearance(false)
            .bordered(false)
            .p_0()
            .text_role(role, cx)
            .line_height(px(LINE_HEIGHT))
            .size_full();
        div()
            .debug_selector(|| "note-editor".to_string())
            .on_action(cx.listener(|note, _: &Escape, window, cx| {
                note.focus.focus(window, cx);
                note.stop_writing(cx);
            }))
            .flex_1()
            .min_h_0()
            .pl(px(text_side(window) - SIDE_OF_THE_EDITOR))
            .pr(px(4.))
            .pt(px(TEXT_TOP - 6.))
            .child(editor)
    }

    fn reading(&self, text: &NoteText, window: &Window, cx: &Context<OpenNote>) -> Stateful<Div> {
        let now = text.now(cx).to_string();
        let shown: AnyElement = if text.is_the_whole_file {
            self.whole_file(&now, cx).into_any_element()
        } else {
            note_text_to_press("note-text", now, &self.pressed_a_link, cx).into_any_element()
        };
        let place = self.text_place.clone();
        let measure = canvas(move |bounds, _, _| place.set(bounds), |_, (), _, _| {})
            .absolute()
            .inset_0();
        div()
            .id("read-note")
            .debug_selector(|| "note-text".to_string())
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .px(px(text_side(window)))
            .pt(px(TEXT_TOP))
            .pb(px(TEXT_TOP))
            .when(self.can_write(), |own| own.cursor_text())
            .on_click(cx.listener(|note, event: &ClickEvent, window, cx| {
                note.text_clicked(event, window, cx);
            }))
            .child(div().relative().w_full().child(shown).child(measure))
    }

    fn text_clicked(
        &mut self,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<OpenNote>,
    ) {
        if self.pressed_a_link.swap(false, Ordering::Relaxed) || !event.standard_click() {
            return;
        }
        let was_dragged = match event {
            ClickEvent::Mouse(click) => {
                let moved = click.up.position - click.down.position;
                f32::from(moved.x.abs().max(moved.y.abs())) > MOVED_TOO_FAR_FOR_A_CLICK
            }
            _ => false,
        };
        if was_dragged || event.click_count() > 1 {
            return;
        }
        let place = self.text_place.get();
        let from_the_top = event.position().y - place.origin.y;
        let share = from_the_top / place.size.height.max(px(1.));
        let now = self.text().map(|text| text.now(cx).to_string());
        let caret = end_of_the_line_at(&now.unwrap_or_default(), share);
        self.start_writing(caret, window, cx);
    }

    fn whole_file(&self, text: &str, cx: &App) -> Div {
        let palette = cx.palette();
        let error = self.row.as_ref().and_then(|row| row.error.as_ref());
        let broken = error.and_then(|error| error.line);
        let lines = text.lines().enumerate().map(|(place, line)| {
            let color = if broken == Some(place as u64 + 1) {
                palette.error
            } else if line == "---" {
                palette.muted
            } else {
                palette.text
            };
            div()
                .min_h(px(19.))
                .text_color(hsla(color))
                .child(line.to_string())
        });
        div()
            .flex()
            .flex_col()
            .text_role(TextRole::Mono, cx)
            .line_height(px(19.))
            .children(lines)
    }

    fn broken_fields(&self, cx: &App) -> Option<Div> {
        let palette = cx.palette();
        let error = self.row.as_ref()?.error.as_ref()?;
        self.text().filter(|text| text.is_the_whole_file)?;
        Some(
            div()
                .debug_selector(|| "broken-fields".to_string())
                .flex()
                .flex_col()
                .flex_none()
                .gap(px(5.))
                .mx(px(SIDE))
                .mt(px(SIDE))
                .px(px(12.))
                .py(px(10.))
                .rounded(px(8.))
                .border_1()
                .border_color(hsla(palette.border))
                .bg(hsla(palette.subtle))
                .child(
                    div()
                        .text_role(TextRole::Button, cx)
                        .text_color(hsla(palette.soon))
                        .child(labels::cant_read_the_fields(error)),
                )
                .child(
                    div()
                        .text_role(TextRole::Detail, cx)
                        .text_color(hsla(palette.text))
                        .child(labels::HOW_TO_FIX_THE_FIELDS),
                ),
        )
    }

    fn cant_open(&self, why: String, cx: &Context<OpenNote>) -> Div {
        let palette = cx.palette();
        let path = self.row.as_ref().map(|row| row.path.clone());
        let show = path.map(|path| {
            button(
                "show-note-in-finder",
                SHOW_IN_FINDER,
                ButtonKind::Secondary,
                cx,
            )
            .debug_selector(|| "show-note-in-finder".to_string())
            .on_click(move |_, _, cx| cx.reveal_path(&path))
        });
        div()
            .debug_selector(|| "cant-open-note".to_string())
            .flex()
            .flex_col()
            .items_start()
            .gap(px(7.))
            .p(px(TEXT_TOP))
            .child(
                div()
                    .text_role(TextRole::Label, cx)
                    .text_color(hsla(palette.text))
                    .child(labels::CANT_OPEN),
            )
            .child(
                div()
                    .text_role(TextRole::Detail, cx)
                    .text_color(hsla(palette.muted))
                    .child(why),
            )
            .children(show.map(|show| show.mt(px(6.))))
    }

    fn conflict_banner(&self, text: &NoteText, cx: &Context<OpenNote>) -> Option<Div> {
        let act =
            |id: &'static str,
             label: &'static str,
             kind: ButtonKind,
             on_click: fn(&mut OpenNote, &mut Window, &mut Context<OpenNote>)| {
                button(id, label, kind, cx)
                    .debug_selector(move || id.to_string())
                    .on_click(cx.listener(move |note, _, window, cx| on_click(note, window, cx)))
            };
        let (title, detail, buttons) = match text.conflict.as_ref()? {
            Conflict::Changed { .. } => (
                labels::CHANGED_ON_DISK,
                labels::YOU_HAVE_UNSAVED_TEXT,
                vec![
                    act(
                        "take-theirs",
                        labels::TAKE_THEIRS,
                        ButtonKind::Secondary,
                        OpenNote::take_theirs,
                    ),
                    act(
                        "keep-mine",
                        labels::KEEP_MINE,
                        ButtonKind::Secondary,
                        OpenNote::keep_mine,
                    ),
                    act(
                        "compare-notes",
                        labels::COMPARE,
                        ButtonKind::Primary,
                        OpenNote::compare,
                    ),
                ],
            ),
            Conflict::NotText => (labels::CHANGED_ON_DISK, labels::IS_NOT_TEXT_NOW, Vec::new()),
            Conflict::Deleted => (
                labels::DELETED_ON_DISK,
                labels::THE_ONLY_COPY,
                vec![
                    act(
                        "close-note",
                        labels::CLOSE,
                        ButtonKind::Secondary,
                        OpenNote::close_the_deleted_note,
                    ),
                    act(
                        "save-note-again",
                        labels::SAVE_IT_AGAIN,
                        ButtonKind::Primary,
                        OpenNote::save_it_again,
                    ),
                ],
            ),
        };
        let shown = Banner {
            tone: Tone::Question,
            title: title.into(),
            detail: detail.into(),
            ask_error: None,
        };
        Some(banner(shown, buttons, cx).debug_selector(|| "note-conflict".to_string()))
    }

    fn compare_head(&self, cx: &Context<OpenNote>) -> Div {
        let palette = cx.palette();
        let title = self.row.as_ref().map(|row| row.title.clone());
        let secondary = |id: &'static str, label: &'static str| {
            button(id, label, ButtonKind::Secondary, cx).debug_selector(move || id.to_string())
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .px(px(SIDE))
            .py(px(8.))
            .border_b_1()
            .border_color(hsla(palette.border))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_role(TextRole::Label, cx)
                    .text_color(hsla(palette.text))
                    .child(title.unwrap_or_default()),
            )
            .child(
                div()
                    .flex_1()
                    .text_role(TextRole::Detail, cx)
                    .text_color(hsla(palette.muted))
                    .child(labels::COMPARE),
            )
            .child(
                secondary("back-to-your-note", labels::BACK).on_click(
                    cx.listener(|note, _, window, cx| note.back_to_your_text(window, cx)),
                ),
            )
            .child(
                secondary("keep-mine", labels::KEEP_MINE)
                    .on_click(cx.listener(|note, _, window, cx| note.keep_mine(window, cx))),
            )
            .child(
                secondary("take-theirs", labels::TAKE_THEIRS)
                    .on_click(cx.listener(|note, _, window, cx| note.take_theirs(window, cx))),
            )
    }

    fn footer(&self, text: &NoteText, window: &Window, cx: &App) -> Div {
        let palette = cx.palette();
        let place = self.where_it_is(text, cx);
        let left = div()
            .debug_selector(|| "note-place".to_string())
            .flex()
            .min_w_0()
            .text_role(place.role, cx)
            .text_color(hsla(if place.is_error {
                palette.error
            } else {
                palette.muted
            }))
            .child(div().min_w_0().truncate().child(place.text))
            .children(place.state.map(|state| div().flex_none().child(state)));
        let right = div()
            .flex_none()
            .max_w_full()
            .truncate()
            .text_role(TextRole::Small, cx)
            .text_color(hsla(palette.muted))
            .child(self.who_sees_it(text, cx));
        let footer = div()
            .debug_selector(|| "note-footer".to_string())
            .flex()
            .flex_none()
            .px(px(SIDE))
            .py(px(9.))
            .border_t_1()
            .border_color(hsla(palette.border))
            .child(left)
            .child(right);
        if is_narrow(window) {
            footer.flex_col().gap(px(5.))
        } else {
            footer.items_center().justify_between().gap(px(16.))
        }
    }

    fn where_it_is(&self, text: &NoteText, cx: &App) -> Place {
        let says = |text: SharedString| Place {
            text,
            state: None,
            role: TextRole::Small,
            is_error: false,
        };
        let plain = |text: &'static str| says(text.into());
        match &text.save {
            SaveState::Failed(why) => {
                return Place {
                    is_error: true,
                    ..says(labels::cant_save(why).into())
                };
            }
            SaveState::WaitsForTakod => return plain(labels::WAITING_FOR_TAKOD),
            SaveState::Saved | SaveState::Saving => {}
        }
        let Some(row) = &self.row else {
            let is_empty = text.now(cx).to_string().trim().is_empty();
            return plain(if is_empty {
                labels::NO_FILE_YET
            } else {
                labels::SAVED_WHEN_THE_LINE_ENDS
            });
        };
        let state = if text.conflict.is_some() {
            labels::NOT_SAVED
        } else if text.has_your_text(cx) {
            labels::SAVING
        } else {
            labels::SAVED
        };
        Place {
            text: labels::shown_path(&row.path).into(),
            state: Some(format!("{DOT}{state}")),
            role: TextRole::MonoSmall,
            is_error: false,
        }
    }

    fn who_sees_it(&self, text: &NoteText, cx: &App) -> String {
        match text.save {
            SaveState::Failed(_) => return labels::IT_IS_NOT_SAVED.to_string(),
            SaveState::WaitsForTakod => return String::new(),
            SaveState::Saved | SaveState::Saving => {}
        }
        let is_broken = self.row.as_ref().is_some_and(|row| row.error.is_some());
        let arms = match self.links().repo {
            _ if is_broken => labels::NOT_SHOWN_TO_ARMS.to_string(),
            Some(repo) => labels::shown_to_arms_in(&name_of_repo(&repo, cx)),
            None => labels::SHOWN_TO_EVERY_ARM.to_string(),
        };
        let wrote = self.row.as_ref().and_then(labels::wrote_this);
        let edited = self.row.as_ref().map(labels::edited);
        let parts = [Some(arms), wrote, edited];
        parts.into_iter().flatten().collect::<Vec<_>>().join(DOT)
    }
}
