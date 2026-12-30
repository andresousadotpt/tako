use std::fs;
use std::path::Path;
use std::sync::Weak;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Worktrees,
    Sessions,
    Agents,
    Notes,
    EverythingElse,
}

impl Part {
    pub const ALL: [Part; 5] = [
        Part::Worktrees,
        Part::Sessions,
        Part::Agents,
        Part::Notes,
        Part::EverythingElse,
    ];

    fn holding(top_folder: &str) -> Part {
        match top_folder {
            "worktrees" => Part::Worktrees,
            "sessions" => Part::Sessions,
            "adapters" | "agents" | "installed-agents" | "node" => Part::Agents,
            "notes" => Part::Notes,
            _ => Part::EverythingElse,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Sizes([u64; Part::ALL.len()]);

impl Sizes {
    pub fn of(&self, part: Part) -> u64 {
        self.0[part as usize]
    }

    pub fn total(&self) -> u64 {
        self.0.iter().sum()
    }

    fn add(&mut self, part: Part, bytes: u64) {
        self.0[part as usize] += bytes;
    }
}

pub struct StillWanted;

pub fn count(home: &Path, still_wanted: &Weak<StillWanted>) -> Option<Sizes> {
    let mut sizes = Sizes::default();
    let mut folders = Vec::new();
    for entry in fs::read_dir(home).into_iter().flatten().flatten() {
        let part = Part::holding(&entry.file_name().to_string_lossy());
        folders.push((part, entry.path()));
    }
    while let Some((part, path)) = folders.pop() {
        if still_wanted.strong_count() == 0 {
            return None;
        }
        match path.symlink_metadata() {
            Ok(found) if found.is_dir() => {
                let inside = fs::read_dir(&path).into_iter().flatten().flatten();
                folders.extend(inside.map(|entry| (part, entry.path())));
            }
            Ok(found) => sizes.add(part, found.len()),
            Err(_) => {}
        }
    }
    Some(sizes)
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;
    use std::sync::Arc;

    use super::*;

    #[test]
    fn each_file_counts_for_its_part_and_no_link_is_followed() {
        let home = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        fs::write(elsewhere.path().join("big"), vec![0; 5000]).unwrap();
        for (path, size) in [
            ("worktrees/api/src/main.rs", 700),
            ("adapters/claude/cli.js", 40),
            ("agents/mine.yaml", 2),
            ("notes/old/a.md", 300),
            ("settings.yaml", 10),
        ] {
            let path = home.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, vec![0; size]).unwrap();
        }
        let link = home.path().join("notes/link");
        symlink(elsewhere.path(), &link).unwrap();
        let link_itself = link.symlink_metadata().unwrap().len();

        let wanted = Arc::new(StillWanted);
        let sizes = count(home.path(), &Arc::downgrade(&wanted)).unwrap();
        let shown = Part::ALL.map(|part| sizes.of(part));
        assert_eq!(shown, [700, 0, 42, 300 + link_itself, 10]);
        assert_eq!(sizes.total(), 1052 + link_itself);
    }

    #[test]
    fn a_count_nobody_waits_for_stops() {
        let home = tempfile::tempdir().unwrap();
        fs::write(home.path().join("settings.yaml"), "a: 1").unwrap();
        assert_eq!(count(home.path(), &Weak::new()), None);
    }
}
