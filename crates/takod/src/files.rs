mod lists;
mod walk;

use std::path::{Path, PathBuf};

use futures::future::join_all;

pub use lists::FileLists;
pub use walk::Paths;

#[derive(Debug, Clone, Default)]
pub struct Listed {
    pub folders: Vec<ListedFolder>,
    pub failed: Vec<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct ListedFolder {
    pub folder: PathBuf,
    pub paths: Paths,
}

pub async fn list(lists: &FileLists, folders: &[PathBuf]) -> Listed {
    let walks = folders.iter().map(|folder| lists.paths(folder));
    let mut listed = Listed::default();
    for (folder, paths) in folders.iter().cloned().zip(join_all(walks).await) {
        match paths {
            Ok(paths) => listed.folders.push(ListedFolder { folder, paths }),
            Err(_) => listed.failed.push(folder),
        }
    }
    listed
}

pub fn best<'a>(
    query: &str,
    folders: &'a [ListedFolder],
    limit: usize,
) -> Vec<(&'a Path, &'a str)> {
    let (owners, paths): (Vec<&Path>, Vec<&str>) = folders
        .iter()
        .flat_map(|listed| {
            let inner = folders_inside(&listed.folder, folders);
            listed
                .paths
                .iter()
                .map(|path| (listed.folder.as_path(), path.as_ref()))
                .filter(move |(_, path)| !is_in_one_of(&inner, path))
        })
        .unzip();
    tako_search::rank(query, &paths, limit)
        .into_iter()
        .map(|found| (owners[found.index], paths[found.index]))
        .collect()
}

fn folders_inside<'a>(outer: &Path, folders: &'a [ListedFolder]) -> Vec<&'a Path> {
    folders
        .iter()
        .filter_map(|listed| listed.folder.strip_prefix(outer).ok())
        .filter(|inner| !inner.as_os_str().is_empty())
        .collect()
}

fn is_in_one_of(folders: &[&Path], path: &str) -> bool {
    folders
        .iter()
        .any(|folder| Path::new(path).starts_with(folder))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(folder: &str, paths: &[&str]) -> ListedFolder {
        ListedFolder {
            folder: PathBuf::from(folder),
            paths: paths.iter().copied().map(Box::from).collect(),
        }
    }

    #[test]
    fn ranks_the_files_of_every_folder_together() {
        let folders = [
            listed("/work/web", &["src/c/l/i/e/n/t.ts"]),
            listed("/work/api", &["src/sync/client.ts", "README.md"]),
        ];
        assert_eq!(
            best("client", &folders, 10),
            [
                (Path::new("/work/api"), "src/sync/client.ts"),
                (Path::new("/work/web"), "src/c/l/i/e/n/t.ts"),
            ]
        );
        assert_eq!(best("client", &folders, 1).len(), 1);
    }

    #[test]
    fn a_file_shows_once_under_the_deepest_folder() {
        let folders = [
            listed("/work/api", &["web/app.ts", "website/app.ts"]),
            listed("/work/api/web", &["app.ts"]),
        ];
        let mut found = best("app", &folders, 10);
        found.sort_unstable();
        assert_eq!(
            found,
            [
                (Path::new("/work/api"), "website/app.ts"),
                (Path::new("/work/api/web"), "app.ts"),
            ]
        );
    }
}
