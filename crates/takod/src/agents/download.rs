use std::fs::{self, File, Permissions};
use std::io::{self, Read};
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::adapter::{self, FetchError, in_a_partial_folder};
use super::installer::{Installer, Job};
use super::manifest;
use super::run::{RunError, run_until_stopped};

pub const INSTALLED_AGENTS: &str = "installed-agents";
pub const ARCHIVE_FILE: &str = ".tako-download";
const TAR: &str = "/usr/bin/tar";
const UNPACK_LIMIT: Duration = Duration::from_secs(300);
const RUNS: u32 = 0o755;
const PROGRAMS_START_WITH: [[u8; 4]; 2] = [[0xcf, 0xfa, 0xed, 0xfe], [0xca, 0xfe, 0xba, 0xbe]];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Download {
    pub url: String,
    pub sha256: String,
    pub program: PathBuf,
}

pub fn folder(home: &Path, name: &str, version: &str) -> PathBuf {
    home.join(INSTALLED_AGENTS)
        .join(format!("{name}@{version}"))
}

pub fn host_of(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|url| url.host_str().map(str::to_string))
        .unwrap_or_else(|| url.to_string())
}

pub fn stays_inside(path: &Path) -> bool {
    let mut depth = 0_usize;
    for part in path.components() {
        match part {
            Component::Normal(_) => depth += 1,
            Component::CurDir => {}
            Component::ParentDir if depth > 0 => depth -= 1,
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return false,
        }
    }
    true
}

pub fn get(
    target: &Path,
    what: &Download,
    installer: &dyn Installer,
    job: &Job,
) -> Result<(), FetchError> {
    in_a_partial_folder(target, |partial| {
        let archive = partial.join(ARCHIVE_FILE);
        installer
            .download(&what.url, &archive, job)
            .map_err(FetchError::Download)?;
        if adapter::sha256_of(&archive)? != what.sha256 {
            return Err(FetchError::Checksum);
        }
        if is_a_program(&archive)? {
            put_in_place(&archive, &partial.join(&what.program))?;
        } else {
            unpack(&archive, partial, job)?;
            fs::remove_file(&archive)?;
        }
        check_links(&partial.canonicalize()?, Path::new(""))?;
        check_program(partial, &what.program)?;
        manifest::record(partial)?;
        Ok(())
    })
}

pub fn is_a_program(file: &Path) -> io::Result<bool> {
    let mut start = Vec::new();
    File::open(file)?.take(4).read_to_end(&mut start)?;
    Ok(PROGRAMS_START_WITH.iter().any(|magic| start == magic))
}

fn put_in_place(file: &Path, program: &Path) -> io::Result<()> {
    if let Some(folder) = program.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::rename(file, program)?;
    fs::set_permissions(program, Permissions::from_mode(RUNS))
}

fn unpack(archive: &Path, into: &Path, job: &Job) -> Result<(), FetchError> {
    let mut tar = Command::new(TAR);
    tar.arg("-xf")
        .arg(archive)
        .arg("-C")
        .arg(into)
        .args(["--no-same-owner", "--no-same-permissions"]);
    match run_until_stopped(&mut tar, UNPACK_LIMIT, &job.switch) {
        Ok(finished) if finished.status.success() => Ok(()),
        Ok(finished) => Err(FetchError::Unpack(finished.stderr)),
        Err(RunError::Start(error)) => Err(FetchError::Disk(error)),
        Err(RunError::TooSlow(_)) => Err(FetchError::Unpack("It took too long.".to_string())),
        Err(RunError::Stopped) => Err(FetchError::Unpack("It was stopped.".to_string())),
    }
}

fn check_links(root: &Path, folder: &Path) -> Result<(), FetchError> {
    for entry in fs::read_dir(root.join(folder))? {
        let entry = entry?;
        let place = folder.join(entry.file_name());
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            if !link_stays_inside(root, folder, &entry.path())? {
                return Err(FetchError::Unpack(format!(
                    "{} links to a place that isn't in the agent's folder.",
                    place.display()
                )));
            }
        } else if kind.is_dir() {
            check_links(root, &place)?;
        }
    }
    Ok(())
}

fn link_stays_inside(root: &Path, folder: &Path, link: &Path) -> io::Result<bool> {
    let target = fs::read_link(link)?;
    let is_written_inside = !target.is_absolute() && stays_inside(&folder.join(&target));
    Ok(is_written_inside && link.canonicalize().is_ok_and(|end| end.starts_with(root)))
}

fn check_program(folder: &Path, program: &Path) -> Result<(), FetchError> {
    if super::env::is_executable(&folder.join(program)) {
        Ok(())
    } else {
        Err(FetchError::Unpack(format!(
            "The download holds no program at {}.",
            program.display()
        )))
    }
}

#[cfg(test)]
pub mod tests {
    use std::os::unix::fs::symlink;

    use super::*;
    use crate::agents::adapter::tests::FakeInstaller;
    use crate::agents::manifest::MANIFEST_FILE;

    pub const SCRIPT: &str = "#!/bin/sh\necho 1.0.0\n";

    pub fn archive_of(folder: &Path) -> Vec<u8> {
        let made = tempfile::tempdir().unwrap();
        let archive = made.path().join("made.tar.gz");
        let status = Command::new(TAR)
            .arg("-czf")
            .arg(&archive)
            .arg("-C")
            .arg(folder)
            .arg(".")
            .status()
            .unwrap();
        assert!(status.success());
        fs::read(archive).unwrap()
    }

    pub fn write_program(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, SCRIPT).unwrap();
        fs::set_permissions(path, Permissions::from_mode(RUNS)).unwrap();
    }

    fn got(bytes: &[u8], program: &str) -> (tempfile::TempDir, Result<(), FetchError>) {
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join("bytes");
        fs::write(&file, bytes).unwrap();
        let what = Download {
            url: "https://example.com/acme.tar.gz".to_string(),
            sha256: adapter::sha256_of(&file).unwrap(),
            program: PathBuf::from(program),
        };
        let target = folder(home.path(), "acme", "1.0.0");
        let result = get(
            &target,
            &what,
            &FakeInstaller::serving(bytes),
            &Job::default(),
        );
        (home, result)
    }

    fn why(result: Result<(), FetchError>) -> String {
        match result {
            Err(FetchError::Unpack(why)) => why,
            other => panic!("expected an unpack error, got {other:?}"),
        }
    }

    #[test]
    fn unpacks_an_archive_and_records_every_file() {
        let source = tempfile::tempdir().unwrap();
        write_program(&source.path().join("bin/acme"));
        let (home, result) = got(&archive_of(source.path()), "bin/acme");
        result.unwrap();
        let installed = folder(home.path(), "acme", "1.0.0");
        assert!(installed.join("bin/acme").is_file());
        assert!(installed.join(MANIFEST_FILE).is_file());
        assert!(!installed.join(ARCHIVE_FILE).exists());
    }

    #[test]
    fn a_bare_program_goes_where_its_name_says() {
        let bytes = [&PROGRAMS_START_WITH[0][..], b"the rest"].concat();
        let (home, result) = got(&bytes, "acme");
        result.unwrap();
        let program = folder(home.path(), "acme", "1.0.0").join("acme");
        assert!(crate::agents::env::is_executable(&program));
    }

    #[test]
    fn a_download_with_another_checksum_leaves_nothing() {
        let home = tempfile::tempdir().unwrap();
        let what = Download {
            url: "https://example.com/acme.tar.gz".to_string(),
            sha256: "0".repeat(64),
            program: PathBuf::from("acme"),
        };
        let target = folder(home.path(), "acme", "1.0.0");
        let installer = FakeInstaller::serving(b"something else");
        let result = get(&target, &what, &installer, &Job::default());
        assert!(matches!(result, Err(FetchError::Checksum)));
        assert!(!target.exists());
        assert!(!adapter::partial_folder(&target).exists());
    }

    #[test]
    fn a_link_out_of_the_folder_is_refused() {
        for target in ["/etc/hosts", "../../secrets"] {
            let source = tempfile::tempdir().unwrap();
            write_program(&source.path().join("acme"));
            symlink(target, source.path().join("notes")).unwrap();
            let (_home, result) = got(&archive_of(source.path()), "acme");
            assert_eq!(
                why(result),
                "notes links to a place that isn't in the agent's folder."
            );
        }
    }

    #[test]
    fn a_link_that_leaves_through_another_link_is_refused() {
        let source = tempfile::tempdir().unwrap();
        write_program(&source.path().join("acme"));
        fs::create_dir_all(source.path().join("a/b/c")).unwrap();
        symlink("../../..", source.path().join("a/b/c/top")).unwrap();
        symlink("a/b/c/top/../..", source.path().join("way-out")).unwrap();
        let (_home, result) = got(&archive_of(source.path()), "acme");
        assert_eq!(
            why(result),
            "way-out links to a place that isn't in the agent's folder."
        );
    }

    #[test]
    fn a_link_to_nothing_is_refused() {
        let source = tempfile::tempdir().unwrap();
        write_program(&source.path().join("acme"));
        symlink("missing", source.path().join("notes")).unwrap();
        let (_home, result) = got(&archive_of(source.path()), "acme");
        assert_eq!(
            why(result),
            "notes links to a place that isn't in the agent's folder."
        );
    }

    #[test]
    fn a_link_inside_the_folder_is_fine() {
        let source = tempfile::tempdir().unwrap();
        write_program(&source.path().join("lib/acme"));
        fs::create_dir_all(source.path().join("bin")).unwrap();
        symlink("../lib/acme", source.path().join("bin/acme")).unwrap();
        let (_home, result) = got(&archive_of(source.path()), "bin/acme");
        result.unwrap();
    }

    #[test]
    fn a_download_with_no_program_says_so() {
        let source = tempfile::tempdir().unwrap();
        fs::write(source.path().join("readme"), "hello").unwrap();
        let (_home, result) = got(&archive_of(source.path()), "acme");
        assert_eq!(why(result), "The download holds no program at acme.");
    }

    #[test]
    fn knows_which_paths_leave_the_folder() {
        for inside in ["acme", "./bin/acme", "bin/../lib/acme"] {
            assert!(stays_inside(Path::new(inside)), "{inside}");
        }
        for outside in ["/bin/acme", "..", "bin/../../acme"] {
            assert!(!stays_inside(Path::new(outside)), "{outside}");
        }
    }
}
