mod around;
pub mod labels;
mod names_row;
mod rows;
mod syntax;
mod tree_view;

use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use futures::FutureExt;
use futures::future::Shared;
use gpui::{AppContext, Context, SharedString, Task};
use tako_protocol::language_server::{FileSymbol, LanguageServerSymbolsParams, TextPlace};

use self::around::names_around;
use self::syntax::Syntax;
use crate::editor::language_server::places::place_at;
use crate::editor::open_files::{FileKey, OpenFile};
use crate::editor::view::EditorView;

pub use self::syntax::has_symbols;
pub use self::tree_view::{OpenTree, bind_keys};

const YOUR_CARET_RESTS_AFTER: Duration = Duration::from_millis(150);

pub type Reading = Shared<Task<Option<Arc<Syntax>>>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum From {
    TheServer,
    TheSyntax,
}

struct Listed {
    symbols: Rc<Vec<FileSymbol>>,
    only_passes_on_names: bool,
    from: From,
    edits: u64,
}

#[derive(Default)]
pub struct FileSymbols {
    edits: u64,
    followed: Option<(usize, u64)>,
    reading: Option<(u64, Reading)>,
    listed: Option<Listed>,
    asked: Option<(u64, From)>,
    around: Vec<SharedString>,
    rests: Option<Task<()>>,
    listing: Option<Task<()>>,
}

impl FileSymbols {
    pub fn edited(&mut self) {
        self.edits += 1;
    }

    pub fn edits(&self) -> u64 {
        self.edits
    }

    fn name_what_is_around(&mut self, caret: TextPlace) {
        let current = self
            .listed
            .as_ref()
            .filter(|listed| listed.edits == self.edits);
        if let Some(listed) = current {
            self.around = names_around(&listed.symbols, caret);
        }
    }

    fn needs(&self, from: From) -> bool {
        let is_listed = self.listed.as_ref().is_some_and(|listed| {
            listed.edits == self.edits && (listed.from == From::TheServer || listed.from == from)
        });
        !is_listed && self.asked != Some((self.edits, from))
    }
}

impl OpenFile {
    pub fn has_symbols(&self) -> bool {
        !self.mode.is_plain && has_symbols(self.language.grammar)
    }

    fn caret_place(&self, cx: &gpui::App) -> TextPlace {
        let state = self.text.read(cx);
        place_at(state.text(), state.cursor())
    }
}

impl EditorView {
    pub(in crate::editor) fn follow_the_caret(&mut self, cx: &mut Context<EditorView>) {
        let Some(file) = self.shown_file().filter(|file| file.has_symbols()) else {
            return;
        };
        let now = (file.text.read(cx).cursor(), file.symbols.edits);
        if file.symbols.followed == Some(now) {
            return;
        }
        let is_new = file.symbols.followed.is_none();
        let (key, caret) = (file.key.clone(), file.caret_place(cx));
        let rests = (!is_new).then(|| {
            let key = key.clone();
            cx.spawn(async move |view, cx| {
                cx.background_executor().timer(YOUR_CARET_RESTS_AFTER).await;
                view.update(cx, |view, cx| view.caret_rests(&key, cx)).ok();
            })
        });
        if let Some(file) = self.files.get_mut(&key) {
            file.symbols.followed = Some(now);
            file.symbols.name_what_is_around(caret);
            file.symbols.rests = rests;
        }
        self.unlight_what_you_left(&key, cx);
        if is_new {
            self.caret_rests(&key, cx);
        }
    }

    fn caret_rests(&mut self, key: &FileKey, cx: &mut Context<EditorView>) {
        if self.shows(key) {
            self.list_the_symbols(key, self.a_server_can_answer(cx), cx);
            self.light_the_same_symbol(key, cx);
        }
    }

    pub(in crate::editor) fn a_server_is_ready(&mut self, cx: &mut Context<EditorView>) {
        let shown = self.shown_file().filter(|file| file.has_symbols());
        let Some(key) = shown.map(|file| file.key.clone()) else {
            return;
        };
        if let Some(file) = self.files.get_mut(&key) {
            file.symbols.asked = None;
        }
        self.list_the_symbols(&key, true, cx);
    }

    pub(in crate::editor) fn read_the_syntax(
        &mut self,
        key: &FileKey,
        cx: &mut Context<EditorView>,
    ) -> Option<Reading> {
        let file = self.files.get_mut(key)?;
        let edits = file.symbols.edits;
        if let Some((read_at, reading)) = &file.symbols.reading
            && *read_at == edits
        {
            return Some(reading.clone());
        }
        let (grammar, text) = (file.language.grammar, file.now(cx));
        let reading = cx
            .background_spawn(async move { Syntax::read(grammar, &text.to_string()).map(Arc::new) })
            .shared();
        file.symbols.reading = Some((edits, reading.clone()));
        Some(reading)
    }

    fn list_the_symbols(
        &mut self,
        key: &FileKey,
        a_server_answers: bool,
        cx: &mut Context<EditorView>,
    ) {
        let from = if a_server_answers {
            From::TheServer
        } else {
            From::TheSyntax
        };
        if !self
            .files
            .get(key)
            .is_some_and(|file| file.symbols.needs(from))
        {
            return;
        }
        let Some(reading) = self.read_the_syntax(key, cx) else {
            return;
        };
        let asking = a_server_answers
            .then(|| self.ask_for_the_symbols(key, cx))
            .flatten();
        let asked_about = key.clone();
        let listing = cx.spawn(async move |view, cx| {
            let Some(syntax) = reading.await else {
                return;
            };
            let flat = |view: &mut EditorView, cx: &mut Context<EditorView>| {
                let symbols = Rc::new(syntax.symbols.clone());
                view.symbols_listed(&asked_about, symbols, &syntax, From::TheSyntax, cx);
            };
            let Some(asking) = asking else {
                view.update(cx, flat).ok();
                return;
            };
            view.update(cx, |view, cx| {
                if view.lists_nothing_yet(&asked_about) {
                    flat(view, cx);
                }
            })
            .ok();
            let answer = asking.await;
            view.update(cx, |view, cx| match answer {
                Some(symbols) => {
                    let symbols = Rc::new(symbols);
                    view.symbols_listed(&asked_about, symbols, &syntax, From::TheServer, cx);
                }
                None => flat(view, cx),
            })
            .ok();
        });
        if let Some(file) = self.files.get_mut(key) {
            file.symbols.asked = Some((file.symbols.edits, from));
            file.symbols.listing = Some(listing);
        }
    }

    fn lists_nothing_yet(&self, key: &FileKey) -> bool {
        let file = self.files.get(key);
        file.is_some_and(|file| file.symbols.listed.is_none())
    }

    fn ask_for_the_symbols(
        &mut self,
        key: &FileKey,
        cx: &mut Context<EditorView>,
    ) -> Option<Task<Option<Vec<FileSymbol>>>> {
        let path = key.path.clone();
        let asking = self.ask_about_the_text(
            &key.path,
            |version, connection, cx| {
                connection.file_symbols(LanguageServerSymbolsParams { path, version }, cx)
            },
            cx,
        )?;
        Some(cx.background_spawn(async move {
            let (version, found) = asking.await?;
            (found.version == version).then_some(found.symbols)
        }))
    }

    fn symbols_listed(
        &mut self,
        key: &FileKey,
        symbols: Rc<Vec<FileSymbol>>,
        syntax: &Syntax,
        from: From,
        cx: &mut Context<EditorView>,
    ) {
        let Some(file) = self.files.get_mut(key) else {
            return;
        };
        let caret = file.caret_place(cx);
        file.symbols.listed = Some(Listed {
            symbols,
            only_passes_on_names: syntax.only_passes_on_names,
            from,
            edits: file.symbols.edits,
        });
        file.symbols.name_what_is_around(caret);
        self.fill_the_tree(cx);
        cx.notify();
    }

    #[cfg(test)]
    pub fn names_around_the_caret(&self) -> Vec<String> {
        let file = self.shown_file();
        let names = file.map(|file| file.symbols.around.iter().map(ToString::to_string));
        names.into_iter().flatten().collect()
    }
}
