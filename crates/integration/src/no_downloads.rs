use std::path::Path;

use takod::agents::adapter::Contents;
use takod::agents::installer::{InstallError, Installer, Job, LockState};

#[derive(Debug, Clone, Copy, Default)]
pub struct NoDownloads;

fn refused(what: &str) -> InstallError {
    InstallError::from(format!("A test tried to download {what}."))
}

impl Installer for NoDownloads {
    fn read(&self, url: &str, _job: &Job) -> Result<String, InstallError> {
        Err(refused(url))
    }

    fn size(&self, _url: &str, _job: &Job) -> Option<u64> {
        None
    }

    fn download(&self, url: &str, _to: &Path, _job: &Job) -> Result<(), InstallError> {
        Err(refused(url))
    }

    fn make_lock(&self, _folder: &Path, _job: &Job) -> Result<(), InstallError> {
        Err(refused("a list of npm packages"))
    }

    fn install(
        &self,
        _folder: &Path,
        _lock: LockState,
        _contents: Contents,
        _job: &Job,
    ) -> Result<(), InstallError> {
        Err(refused("npm packages"))
    }
}
