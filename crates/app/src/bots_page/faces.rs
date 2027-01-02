mod draw;

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use gpui::{Context, FocusHandle, ImageSource, PathPromptOptions, Window};
use tako_platform::picture::square_png;
use tako_protocol::bot::setup::{BotChange, BotSaveParams, BotSetFaceParams};
use tako_protocol::bot::{Bot, Face};

use super::settings::Setting;
use super::{BotsPage, labels};

const SIDE: u16 = 256;
const MOST_BYTES: u64 = 64 * 1024 * 1024;
const DRAWN: [Face; 4] = [Face::Robot, Face::Cat, Face::Ghost, Face::Frog];

pub(super) struct Faces {
    focus: FocusHandle,
    focus_before: Option<FocusHandle>,
    trouble: Option<&'static str>,
}

fn picture_in(path: &Path) -> io::Result<Option<String>> {
    let mut file = Vec::new();
    let read = File::open(path)?
        .take(MOST_BYTES + 1)
        .read_to_end(&mut file)?;
    if read as u64 > MOST_BYTES {
        return Ok(None);
    }
    Ok(square_png(&file, SIDE).map(|png| STANDARD.encode(png)))
}

fn picture_of(bot: &Bot) -> ImageSource {
    let own = format!("faces/{}.png", bot.id.name);
    ImageSource::from(bot.path.with_file_name(own))
}

impl BotsPage {
    pub(super) fn open_the_faces(&mut self, window: &mut Window, cx: &mut Context<BotsPage>) {
        let focus = cx.focus_handle();
        let focus_before = window.focused(cx);
        focus.focus(window, cx);
        self.faces = Some(Faces {
            focus,
            focus_before,
            trouble: None,
        });
        cx.notify();
    }

    fn close_the_faces(&mut self, window: &mut Window, cx: &mut Context<BotsPage>) {
        if let Some(before) = self.faces.take().and_then(|faces| faces.focus_before) {
            before.focus(window, cx);
        }
        cx.notify();
    }

    fn pick_a_face(&mut self, face: Face, window: &mut Window, cx: &mut Context<BotsPage>) {
        self.close_the_faces(window, cx);
        let Some((bot, hash)) = self.selected_and_its_hash() else {
            return;
        };
        let params = BotSaveParams {
            bot: bot.clone(),
            hash,
            change: BotChange::Face(face),
        };
        let saving = self
            .connection
            .update(cx, |connection, cx| connection.save_bot(params, cx));
        self.follow_the_save(bot, Setting::Face, saving, cx);
    }

    fn upload_a_face(&mut self, window: &mut Window, cx: &mut Context<BotsPage>) {
        let picking = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(labels::USE_THIS_PICTURE.into()),
        });
        let picked_for = self.selected.clone();
        cx.spawn_in(window, async move |page, cx| {
            let Ok(Ok(Some(paths))) = picking.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let reading = cx
                .background_executor()
                .spawn(async move { picture_in(&path) });
            let picture = reading.await;
            page.update_in(cx, |page, window, cx| {
                if page.selected != picked_for {
                    return;
                }
                match picture {
                    Ok(Some(png)) => page.save_the_picture(png, window, cx),
                    Ok(None) => page.cant_use_it(labels::NO_PICTURE, cx),
                    Err(_) => page.cant_use_it(labels::CANT_READ_IT, cx),
                }
            })
            .ok();
        })
        .detach();
    }

    fn cant_use_it(&mut self, why: &'static str, cx: &mut Context<BotsPage>) {
        if let Some(faces) = &mut self.faces {
            faces.trouble = Some(why);
        }
        cx.notify();
    }

    fn save_the_picture(&mut self, png: String, window: &mut Window, cx: &mut Context<BotsPage>) {
        self.close_the_faces(window, cx);
        let old = self.selected_bot().map(picture_of);
        let Some((bot, hash)) = self.selected_and_its_hash() else {
            return;
        };
        let params = BotSetFaceParams {
            bot: bot.clone(),
            hash,
            png,
        };
        let setting = self
            .connection
            .update(cx, |connection, cx| connection.set_bot_face(params, cx));
        let saving = cx.spawn(async move |_, cx| {
            let saved = setting.await;
            if let Some(old) = old {
                cx.update(|cx| old.remove_asset(cx));
            }
            saved
        });
        self.follow_the_save(bot, Setting::Face, saving, cx);
    }
}
