use tako_protocol::storage::RepoId;

use crate::daemon::Daemon;
use crate::files::FolderFiles;
use crate::loops::record::TaskRun;

pub(super) struct TaskFiles<'a>(Vec<(&'a RepoId, FolderFiles)>);

impl<'a> TaskFiles<'a> {
    pub(super) async fn of(
        daemon: &Daemon,
        run: &'a TaskRun,
        first: Option<&RepoId>,
    ) -> TaskFiles<'a> {
        let (mine, others): (Vec<_>, Vec<_>) =
            run.places.iter().partition(|(repo, _)| Some(repo) == first);
        let mut listed = Vec::new();
        for (repo, place) in mine.into_iter().chain(others) {
            if let Ok(files) = daemon.file_lists().files(place.folder()).await {
                listed.push((repo, files));
            }
        }
        TaskFiles(listed)
    }

    pub(super) fn repo_with(&self, file: &str) -> Option<&'a RepoId> {
        let holds_it = |(_, files): &&(&RepoId, FolderFiles)| {
            let mut paths = files.paths.iter();
            paths.any(|path| AsRef::<str>::as_ref(path) == file)
        };
        self.0.iter().find(holds_it).map(|(repo, _)| *repo)
    }
}
