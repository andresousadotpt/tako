use gpui::{App, AppContext, AsyncWindowContext, Context, Task, WeakEntity, Window};
use tako_protocol::language_server::{EditAction, Language, ServerState};

use super::{NotMade, labels};
use crate::editor::formatter::Formatter;
use crate::editor::language_server::labels::why_no_answer;
use crate::editor::language_server::status::{Act, ServerNote};
use crate::editor::open_files::FileKey;
use crate::editor::view::EditorView;
use crate::parts::status_line::StatusTone;

const TRIES: usize = 2;

type Changed = Result<Option<usize>, NotMade>;

impl EditorView {
    pub(in crate::editor) fn format_the_file(
        &mut self,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        let Some(file) = self.file_to_change() else {
            return;
        };
        let looking = self.look_for_another_formatter(&file, cx);
        self.language.edits.making = Some(cx.spawn_in(window, async move |view, cx| {
            let another = looking.await;
            let format = view.update(cx, |view, cx| {
                if let Some(another) = another {
                    view.say_who_formats(&file, another, cx);
                    return None;
                }
                view.can_ask_in(&file, cx).then(|| view.format_action())?
            });
            let Ok(Some(format)) = format else {
                return;
            };
            let changed = change_the_file(&view, &file, format, cx).await;
            view.update(cx, |view, cx| view.say_what_format_did(&file, changed, cx))
                .ok();
        }));
    }

    pub fn organize_the_imports(&mut self, window: &mut Window, cx: &mut Context<EditorView>) {
        let file = self.file_to_change();
        let file = file.filter(|file| Language::of(&file.path) == Some(Language::Typescript));
        let Some(file) = file.filter(|file| self.can_ask_in(file, cx)) else {
            return;
        };
        self.language.edits.making = Some(cx.spawn_in(window, async move |view, cx| {
            let organize = EditAction::OrganizeImports;
            let changed = change_the_file(&view, &file, organize, cx).await;
            if matches!(changed, Ok(Some(_))) {
                view.update(cx, |view, cx| {
                    let says = ServerNote::plain(labels::ORGANIZED_THE_IMPORTS);
                    view.say_for_a_moment(&file, says, cx);
                })
                .ok();
            }
        }));
    }

    fn file_to_change(&self) -> Option<FileKey> {
        let file = self.shown_file().filter(|file| !file.is_read_only())?;
        (!self.compares_the_shown_file()).then(|| file.key.clone())
    }

    fn can_ask_in(&self, file: &FileKey, cx: &App) -> bool {
        self.shows(file) && self.a_server_can_answer(cx)
    }

    fn format_action(&self) -> Option<EditAction> {
        let file = self.shown_file()?;
        Some(EditAction::Format {
            indent: file.indent,
        })
    }

    fn say_who_formats(
        &mut self,
        file: &FileKey,
        formatter: Formatter,
        cx: &mut Context<EditorView>,
    ) {
        let says = ServerNote {
            act: Some(Act::OpenATerminal),
            ..ServerNote::plain(labels::format_in_the_terminal(formatter))
        };
        self.say_until_you_move(file, says, cx);
    }

    fn say_what_format_did(
        &mut self,
        file: &FileKey,
        changed: Changed,
        cx: &mut Context<EditorView>,
    ) {
        let why = match changed {
            Ok(Some(lines)) => {
                let says = ServerNote::plain(labels::formatted(lines));
                return self.say_for_a_moment(file, says, cx);
            }
            Ok(None) => {
                let says = ServerNote::plain(labels::ALREADY_FORMATTED);
                return self.say_for_a_moment(file, says, cx);
            }
            Err(NotMade::Refused(Some(why))) => why,
            Err(NotMade::NoAnswer) => match self.server_of(&file.path, cx) {
                Some(server) if server.state == ServerState::Running => {
                    why_no_answer(server.language, false)
                }
                Some(server) if server.state == ServerState::Stopped => {
                    why_no_answer(server.language, true)
                }
                _ => return,
            },
            Err(NotMade::Refused(None) | NotMade::TheTextChanged) => {
                labels::THE_FILE_CHANGED.to_string()
            }
        };
        let name = file.path.file_name().unwrap_or_default().to_string_lossy();
        let says = ServerNote::plain(labels::cant_format(&name, &why)).toned(StatusTone::Bad);
        self.say_until_you_move(file, says, cx);
    }

    pub(in crate::editor) fn look_for_another_formatter(
        &mut self,
        file: &FileKey,
        cx: &mut Context<EditorView>,
    ) -> Task<Option<Formatter>> {
        let path = file.path.clone();
        if Language::of(&path) != Some(Language::Typescript) {
            return Task::ready(None);
        }
        let looking = cx.background_spawn(async move { Formatter::of_the_repo(&path) });
        let file = file.clone();
        cx.spawn(async move |view, cx| {
            let found = looking.await;
            view.update(cx, |view, cx| {
                if let Some(file) = view.files.get_mut(&file)
                    && file.another_formatter != found
                {
                    file.another_formatter = found;
                    cx.notify();
                }
            })
            .ok();
            found
        })
    }
}

async fn change_the_file(
    view: &WeakEntity<EditorView>,
    file: &FileKey,
    action: EditAction,
    cx: &mut AsyncWindowContext,
) -> Changed {
    for _ in 0..TRIES {
        let making = view.update(cx, |view, cx| view.make_edits(&file.path, action, cx));
        let Ok(Some(making)) = making else {
            return Err(NotMade::NoAnswer);
        };
        let applied = match making.await {
            Ok(Some(made)) => {
                let applied = view.update_in(cx, |view, window, cx| {
                    let applied = view.apply(file, &made, window, cx);
                    applied.map(|()| Some(made.lines))
                });
                applied.unwrap_or(Err(NotMade::NoAnswer))
            }
            Ok(None) => Ok(None),
            Err(why) => Err(why),
        };
        if !matches!(applied, Err(NotMade::TheTextChanged)) {
            return applied;
        }
    }
    Err(NotMade::TheTextChanged)
}
