mod call;
mod lines;

use gpui::{
    AnyElement, App, Bounds, Context, InteractiveElement, Pixels, SharedString, Task, Window, px,
};
use gpui_component::ActiveTheme;
use tako_protocol::language_server::{Language, LanguageServerSignatureParams, Signature};

use self::call::{Call, call_at};
use self::lines::{colors, on_one_line, one_per_line};
use super::at_the_line::{Side, at_the_line};
use super::change::Change;
use super::labels;
use super::places::place_at;
use super::reason::{AskedFor, Reason, WhyNot};
use crate::editor::open_files::FileKey;
use crate::editor::view::EditorView;
use crate::markdown::{first_part_without_marks, without_brackets_of_dead_links};
use crate::parts::reason_card::TEXT_STARTS_AT;
use crate::parts::signature_card::{Styles, signature_card};
use crate::text_width::letter_width;
use crate::theme::type_scale::TextRole;

const OPENS: [char; 2] = ['(', ','];
const FROM_THE_EDGE: f32 = 16.;
const AROUND_THE_LINES: f32 = 20.;
const DOCS: f32 = 18.;
const LINE: f32 = 18.;
const LONGEST_DOCS: usize = 300;

pub struct OpenSignature {
    file: FileKey,
    call: Option<Call>,
    caret: usize,
    you_asked: bool,
    is_asking: bool,
    shown: Option<Shown>,
    _asking: Task<()>,
}

struct Shown {
    docs: Option<SharedString>,
    signature: Signature,
    styles: Styles,
}

impl Shown {
    fn new(signature: Signature) -> Shown {
        Shown {
            docs: docs_of(&signature),
            signature,
            styles: Styles::default(),
        }
    }
}

fn docs_of(signature: &Signature) -> Option<SharedString> {
    if signature.parameters.is_empty() {
        return Some(labels::NO_PARAMETERS.into());
    }
    let docs = without_brackets_of_dead_links(signature.docs.as_ref()?);
    let docs = first_part_without_marks(&docs);
    let docs = match docs.char_indices().nth(LONGEST_DOCS) {
        Some((end, _)) => format!("{}…", &docs[..end]),
        None => docs,
    };
    (!docs.is_empty()).then(|| docs.into())
}

impl EditorView {
    pub(super) fn show_the_signature_after(
        &mut self,
        change: Change,
        cx: &mut Context<EditorView>,
    ) {
        let opens = matches!(change, Change::Typed(letter) if OPENS.contains(&letter));
        let open = self.language.signature.as_ref();
        if let Some(open) = open.filter(|open| open.is_asking) {
            self.ask_for_the_signature(open.you_asked, cx);
        } else if open.is_some() {
            self.follow_the_signature(cx);
        } else if opens && self.a_server_can_answer(cx) {
            self.ask_for_the_signature(false, cx);
        }
    }

    pub(super) fn follow_the_signature(&mut self, cx: &mut Context<EditorView>) {
        let Some(open) = &self.language.signature else {
            return;
        };
        let Some(file) = self.shown_file().filter(|file| file.key == open.file) else {
            self.language.signature = None;
            return;
        };
        let caret = file.text.read(cx).cursor();
        if caret == open.caret {
            return;
        }
        let call = call_at(&file.now(cx), caret);
        let is_the_same_call = call == open.call;
        if let Some(open) = &mut self.language.signature {
            open.caret = caret;
        }
        if !is_the_same_call {
            self.ask_for_the_signature(false, cx);
        }
    }

    pub(in crate::editor) fn show_signature(&mut self, cx: &mut Context<EditorView>) {
        self.close_hover_card(cx);
        self.language.reason = None;
        if self.a_server_can_answer(cx) {
            self.ask_for_the_signature(true, cx);
        } else {
            self.say_why_there_is_no_signature(WhyNot::NoServerAnswers, cx);
        }
    }

    fn ask_for_the_signature(&mut self, you_asked: bool, cx: &mut Context<EditorView>) {
        let Some(file) = self.shown_file() else {
            return;
        };
        let (key, text) = (file.key.clone(), file.now(cx));
        let caret = file.text.read(cx).cursor();
        let (path, at) = (key.path.clone(), place_at(&text, caret));
        let asking = self.ask_about_the_text(
            &key.path,
            move |version, connection, cx| {
                let params = LanguageServerSignatureParams { path, version, at };
                connection.signature(params, cx)
            },
            cx,
        );
        let asking = cx.spawn(async move |view, cx| {
            let found = match asking {
                Some(asking) => asking.await,
                None => None,
            };
            let found = found
                .filter(|(version, found)| found.version == *version)
                .map(|(_, found)| found.signature);
            view.update(cx, |view, cx| view.found_the_signature(found, cx))
                .ok();
        });
        let before = self.language.signature.take();
        self.language.signature = Some(OpenSignature {
            shown: before
                .filter(|open| open.file == key)
                .and_then(|open| open.shown),
            file: key,
            call: call_at(&text, caret),
            caret,
            you_asked,
            is_asking: true,
            _asking: asking,
        });
    }

    fn found_the_signature(
        &mut self,
        found: Option<Option<Signature>>,
        cx: &mut Context<EditorView>,
    ) {
        let Some(open) = &mut self.language.signature else {
            return;
        };
        let you_asked = open.you_asked;
        open.is_asking = false;
        cx.notify();
        match found {
            Some(Some(signature)) => {
                open.shown = Some(Shown::new(signature));
                self.color_the_signature(cx);
            }
            Some(None) => {
                self.language.signature = None;
                if you_asked {
                    let reason = Reason::new(labels::NO_FUNCTION_CALL_HERE, AskedFor::Signature);
                    self.say_at_your_caret(reason, cx);
                }
            }
            None => {
                self.language.signature = None;
                if you_asked {
                    self.say_why_there_is_no_signature(WhyNot::NoAnswer, cx);
                }
            }
        }
    }

    pub(in crate::editor) fn color_the_signature(&mut self, cx: &App) {
        let theme = cx.theme().highlight_theme.clone();
        let Some(open) = &mut self.language.signature else {
            return;
        };
        let file = self.files.get(&open.file);
        let language = Language::of(&open.file.path);
        if let (Some(shown), Some(file), Some(language)) = (&mut open.shown, file, language) {
            let grammar = file.language.grammar;
            shown.styles = colors(&shown.signature, language, grammar, &theme);
        }
    }

    fn say_why_there_is_no_signature(&mut self, why: WhyNot, cx: &mut Context<EditorView>) {
        let caret = self.shown_file().map(|file| file.text.read(cx).cursor());
        if let Some(caret) = caret {
            self.say_why_not(why, AskedFor::Signature, caret, cx);
        }
    }

    fn say_at_your_caret(&mut self, reason: Reason, cx: &mut Context<EditorView>) {
        let caret = self.shown_file().map(|file| file.text.read(cx).cursor());
        if let Some(caret) = caret {
            self.show_the_reason(reason, caret, cx);
        }
    }

    pub(super) fn render_signature(
        &self,
        window: &Window,
        cx: &Context<EditorView>,
    ) -> Option<AnyElement> {
        let open = self.language.signature.as_ref()?;
        let shown = open.shown.as_ref()?;
        let file = self.shown_file().filter(|file| file.key == open.file)?;
        if self.menu.is_some() || self.compares_the_shown_file() {
            return None;
        }
        let state = file.text.read(cx);
        let line = state.range_to_bounds(&(open.caret..open.caret))?;
        let name = open
            .call
            .and_then(|call| state.range_to_bounds(&(call.name..call.name)))
            .filter(|name| name.top() == line.top());
        let area = state.input_bounds();
        let one_line = on_one_line(&shown.signature, &shown.styles);
        let lines = if width_of(&shown.signature.label, cx) <= area.size.width {
            one_line
        } else {
            one_per_line(&shown.signature, &shown.styles)
        };
        let docs = shown.docs.clone();
        let height =
            AROUND_THE_LINES + LINE * lines.len() as f32 + docs.as_ref().map_or(0., |_| DOCS);
        let side = self.side_of_the_signature(px(height), line, area, window, cx)?;
        let card = signature_card(lines, docs, cx)
            .debug_selector(|| "signature-card".to_string())
            .occlude();
        Some(at_the_line(name.unwrap_or(line), side, card))
    }

    fn side_of_the_signature(
        &self,
        height: Pixels,
        line: Bounds<Pixels>,
        area: Bounds<Pixels>,
        window: &Window,
        cx: &App,
    ) -> Option<Side> {
        let list = self.side_of_the_names(window, cx);
        let has_room_above = line.top() - height >= area.top();
        match list {
            Some(Side::Above) => Some(Side::Below),
            _ if has_room_above => Some(Side::Above),
            Some(Side::Below) => None,
            None => Some(Side::Below),
        }
    }

    #[cfg(test)]
    pub fn signature_docs(&self) -> Option<String> {
        let shown = self.language.signature.as_ref()?.shown.as_ref()?;
        shown.docs.as_ref().map(ToString::to_string)
    }

    #[cfg(test)]
    pub fn signature_text(&self) -> Option<String> {
        let shown = self.language.signature.as_ref()?.shown.as_ref()?;
        let signature = &shown.signature;
        let active = signature
            .active
            .and_then(|active| signature.parameters.get(active));
        let active = active.map_or("", |span| {
            &signature.label[span.start as usize..span.end as usize]
        });
        Some(format!("{} [{active}]", signature.label))
    }
}

fn width_of(label: &str, cx: &App) -> Pixels {
    let letter = letter_width(px(TextRole::Mono.style().size), cx);
    letter * label.chars().count() as f32 + px(2. * (TEXT_STARTS_AT + FROM_THE_EDGE))
}
