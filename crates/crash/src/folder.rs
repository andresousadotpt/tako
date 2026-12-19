use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use crate::report::CrashReport;

pub const CRASHES_FOLDER: &str = "crashes";
const FOLDER_MODE: u32 = 0o700;
const FILE_MODE: u32 = 0o600;
const EXTENSION: &str = "txt";
const MAX_SAME_NAME: u32 = 100;

pub fn crashes_folder(home: &Path) -> PathBuf {
    home.join(CRASHES_FOLDER)
}

pub fn save(home: &Path, report: &CrashReport) -> io::Result<PathBuf> {
    let folder = crashes_folder(home);
    DirBuilder::new()
        .recursive(true)
        .mode(FOLDER_MODE)
        .create(&folder)?;
    let (path, mut file) = create_new_file(&folder, &report.file_stem())?;
    file.write_all(report.to_text().as_bytes())?;
    file.sync_all()?;
    Ok(path)
}

pub fn reports(home: &Path) -> io::Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(crashes_folder(home)) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries?,
    };
    let mut paths = Vec::new();
    for entry in entries {
        let path = entry?.path();
        if path
            .extension()
            .is_some_and(|extension| extension == EXTENSION)
        {
            paths.push(path);
        }
    }
    paths.sort_by(|first, second| second.cmp(first));
    Ok(paths)
}

fn create_new_file(folder: &Path, stem: &str) -> io::Result<(PathBuf, File)> {
    for attempt in 1..=MAX_SAME_NAME {
        let path = folder.join(file_name(stem, attempt));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(FILE_MODE)
            .open(&path)
        {
            Ok(file) => return Ok((path, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        format!("{MAX_SAME_NAME} crash reports named {stem} already exist"),
    ))
}

fn file_name(stem: &str, attempt: u32) -> String {
    if attempt == 1 {
        format!("{stem}.{EXTENSION}")
    } else {
        format!("{stem}-{attempt}.{EXTENSION}")
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use tako_testkit::TempHome;

    use super::*;

    fn report_at(time: &str) -> CrashReport {
        CrashReport {
            program: "takod".to_string(),
            tako_version: "0.1.0".to_string(),
            macos_version: "15.2".to_string(),
            time: time.to_string(),
            trace: "boom\n".to_string(),
        }
    }

    fn mode(path: &Path) -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn saves_the_text_with_private_modes() {
        let home = TempHome::new();
        let report = report_at("2026-12-19T00:53:53Z");
        let path = save(home.path(), &report).unwrap();
        assert_eq!(
            path,
            crashes_folder(home.path()).join("2026-12-19T00-53-53Z-takod.txt")
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), report.to_text());
        assert_eq!(mode(&path), FILE_MODE);
        assert_eq!(mode(&crashes_folder(home.path())), FOLDER_MODE);
    }

    #[test]
    fn a_second_crash_in_the_same_second_gets_a_number() {
        let home = TempHome::new();
        let report = report_at("2026-12-19T00:53:53Z");
        save(home.path(), &report).unwrap();
        let second = save(home.path(), &report).unwrap();
        assert!(second.ends_with("2026-12-19T00-53-53Z-takod-2.txt"));
    }

    #[test]
    fn lists_reports_newest_first() {
        let home = TempHome::new();
        let older = save(home.path(), &report_at("2026-12-18T10:00:00Z")).unwrap();
        let newer = save(home.path(), &report_at("2026-12-19T10:00:00Z")).unwrap();
        fs::write(crashes_folder(home.path()).join("notes.md"), "").unwrap();
        assert_eq!(reports(home.path()).unwrap(), vec![newer, older]);
    }

    #[test]
    fn no_folder_means_no_reports() {
        let home = TempHome::new();
        assert!(reports(home.path()).unwrap().is_empty());
    }
}
