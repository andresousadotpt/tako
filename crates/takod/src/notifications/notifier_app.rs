use std::fmt::Debug;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const OPEN: &str = "/usr/bin/open";
const IN_THE_BACKGROUND: [&str; 3] = ["-n", "-g", "-j"];
const WITH: &str = "--args";
const BUNDLE: &str = "tako Notifier.app";
const IN_THE_APP: &str = "../Helpers";

pub trait OpenNotifier: Debug + Send + Sync {
    fn is_there(&self) -> bool;
    fn open(&self, takod: &Path) -> io::Result<()>;
}

#[derive(Debug)]
pub struct NotifierApp {
    places: Vec<PathBuf>,
}

impl NotifierApp {
    pub fn next_to_takod() -> NotifierApp {
        let takod = std::env::current_exe().ok();
        let folder = takod.as_deref().and_then(|takod| takod.parent());
        let places = folder.map_or(Vec::new(), |folder| {
            vec![folder.join(IN_THE_APP).join(BUNDLE), folder.join(BUNDLE)]
        });
        NotifierApp { places }
    }

    fn bundle(&self) -> Option<&PathBuf> {
        self.places.iter().find(|place| place.is_dir())
    }
}

impl OpenNotifier for NotifierApp {
    fn is_there(&self) -> bool {
        self.bundle().is_some()
    }

    fn open(&self, takod: &Path) -> io::Result<()> {
        let bundle = self.bundle().ok_or(io::ErrorKind::NotFound)?;
        let opened = Command::new(OPEN)
            .args(IN_THE_BACKGROUND)
            .arg(bundle)
            .arg(WITH)
            .arg(takod)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()?;
        if opened.success() {
            Ok(())
        } else {
            Err(io::Error::other(format!("open ended with {opened}")))
        }
    }
}
