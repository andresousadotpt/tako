use gpui::Context;
use tako_protocol::file::{FileFindParams, FoundFile};
use tako_protocol::guess::GuessedFile;
use tako_protocol::session::SessionInfo;

use super::{Asked, GuessCard};

const MOST_FOUND: usize = 3;

impl GuessCard {
    pub(super) fn search(&mut self, cx: &mut Context<GuessCard>) {
        let (Some(session), Some(asked)) = (self.session.clone(), &self.asked) else {
            return;
        };
        let params = FileFindParams {
            session,
            query: asked.field.read(cx).value().trim().to_string(),
            limit: Some(MOST_FOUND),
        };
        let finding = self
            .connection
            .update(cx, |connection, cx| connection.find_files(params, cx));
        let search = cx.spawn(async move |card, cx| {
            let Ok(result) = finding.await else {
                return;
            };
            card.update(cx, |card, cx| card.show_found(&result.files, cx))
                .ok();
        });
        if let Some(asked) = &mut self.asked {
            asked.search = Some(search);
        }
    }

    fn show_found(&mut self, files: &[FoundFile], cx: &mut Context<GuessCard>) {
        let Some(info) = self.live(cx).map(|live| live.info()) else {
            return;
        };
        let found = files
            .iter()
            .filter_map(|file| in_the_guess(file, info))
            .collect();
        if let Some(asked) = &mut self.asked {
            asked.found = found;
        }
        cx.notify();
    }

    pub(super) fn pick_or_drop(&mut self, file: &GuessedFile, cx: &mut Context<GuessCard>) {
        if let Some(asked) = &mut self.asked
            && !asked.files.remove(file)
        {
            asked.files.insert(file.clone());
        }
        self.you_did_something(cx);
    }
}

impl Asked {
    pub(super) fn listed_files(&self) -> Vec<(GuessedFile, bool)> {
        let is_found = |file: &&GuessedFile| self.found.contains(file);
        let picked_before = self.files.iter().filter(|file| !is_found(file));
        picked_before
            .chain(&self.found)
            .map(|file| (file.clone(), self.files.contains(file)))
            .collect()
    }
}

fn in_the_guess(file: &FoundFile, info: &SessionInfo) -> Option<GuessedFile> {
    let own = info
        .repos
        .iter()
        .find(|entry| entry.folder == file.folder)?;
    Some(GuessedFile {
        repo: own.repo.clone(),
        path: file.path.to_str()?.to_string(),
    })
}
