use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::Duration;

use sha2::{Digest, Sha256};
use tako_platform::files::free_space;

use crate::index::create_private_folder;
use crate::meaning::model::ModelPaths;

const RELEASE: &str = "https://github.com/andresousadotpt/tako/releases/download/models-1";
const USER_AGENT: &str = "tako";
const CURL: &str = "/usr/bin/curl";
const LONGEST_SILENCE_SECONDS: &str = "30";
const LEAST_BYTES_A_SECOND: &str = "1";
const CURL_HTTP_ERROR: i32 = 22;
const CURL_WRITE_ERROR: i32 = 23;
const LOOK_EVERY: Duration = Duration::from_millis(100);
const PART: &str = "part";
const HASH_BUFFER: usize = 1024 * 1024;
const MB: f64 = 1_000_000.0;
const GB: f64 = 1_000_000_000.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelFile {
    pub name: String,
    pub sha256: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelSource {
    pub folder_url: String,
    pub model: ModelFile,
    pub tokenizer: ModelFile,
}

impl ModelSource {
    pub fn release() -> ModelSource {
        let file = |name: &str, sha256: &str, bytes| ModelFile {
            name: name.to_string(),
            sha256: sha256.to_string(),
            bytes,
        };
        ModelSource {
            folder_url: RELEASE.to_string(),
            model: file(
                "qwen3-embedding-0.6b.int8.onnx",
                "6d0ea863f78b4a84afa3c7fcba1ec341572b5e28121aef77b7092b1dfdf679c7",
                613_527_539,
            ),
            tokenizer: file(
                "qwen3-embedding-0.6b.tokenizer.json",
                "def76fb086971c7867b829c23a26261e38d9d74e02139253b38aeb9df8b4b50a",
                11_423_705,
            ),
        }
    }

    pub fn bytes(&self) -> u64 {
        self.files().iter().map(|file| file.bytes).sum()
    }

    pub fn is_complete_in(&self, folder: &Path) -> bool {
        self.files()
            .iter()
            .all(|file| size(&folder.join(&file.name)) == file.bytes)
    }

    pub fn paths_in(&self, folder: &Path) -> ModelPaths {
        ModelPaths {
            model: folder.join(&self.model.name),
            tokenizer: folder.join(&self.tokenizer.name),
        }
    }

    fn curl(&self, file: &ModelFile, part: &Path) -> Command {
        let scheme = self.folder_url.split(':').next().unwrap_or_default();
        let only_this_scheme = format!("={scheme}");
        let mut curl = Command::new(CURL);
        curl.args(["--disable", "--fail", "--silent", "--location"])
            .args(["--proto", &only_this_scheme])
            .args(["--proto-redir", &only_this_scheme])
            .args(["--user-agent", USER_AGENT])
            .args(["--connect-timeout", LONGEST_SILENCE_SECONDS])
            .args(["--speed-time", LONGEST_SILENCE_SECONDS])
            .args(["--speed-limit", LEAST_BYTES_A_SECOND])
            .args(["--continue-at", "-"])
            .arg("--output")
            .arg(part)
            .arg(format!("{}/{}", self.folder_url, file.name))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        curl
    }

    fn files(&self) -> [&ModelFile; 2] {
        [&self.model, &self.tokenizer]
    }

    pub fn done_in(&self, folder: &Path) -> u64 {
        self.files()
            .iter()
            .map(|file| {
                let whole = size(&folder.join(&file.name));
                whole.max(size(&part_of(folder, file)))
            })
            .sum()
    }

    pub fn remove_from(&self, folder: &Path) -> io::Result<()> {
        for file in self.files() {
            remove(&folder.join(&file.name))?;
        }
        Ok(())
    }

    pub fn remove_parts_from(&self, folder: &Path) -> io::Result<()> {
        for file in self.files() {
            remove(&part_of(folder, file))?;
        }
        Ok(())
    }
}

#[derive(Debug)]
pub enum DownloadError {
    Stopped,
    Connection { done: u64, total: u64 },
    Refused,
    NoSpace { needed: u64, free: u64 },
    AnotherFile(String),
    Disk(io::Error),
}

impl fmt::Display for DownloadError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DownloadError::Stopped => write!(formatter, "You stopped it."),
            DownloadError::Connection { done, total } => write!(
                formatter,
                "The connection stopped at {} of {} MB.",
                (*done as f64 / MB).floor(),
                (*total as f64 / MB).round()
            ),
            DownloadError::Refused => write!(formatter, "GitHub refused the download."),
            DownloadError::NoSpace { needed, free } => write!(
                formatter,
                "It needs {:.1} GB, and your disk has {:.1} GB free.",
                (*needed as f64 / GB * 10.0).ceil() / 10.0,
                (*free as f64 / GB * 10.0).floor() / 10.0
            ),
            DownloadError::AnotherFile(name) => {
                write!(formatter, "{name} isn't the file tako expects.")
            }
            DownloadError::Disk(error) if error.kind() == io::ErrorKind::StorageFull => {
                write!(formatter, "No space left on the disk.")
            }
            DownloadError::Disk(error) => write!(formatter, "tako can't save it: {error}"),
        }
    }
}

impl From<io::Error> for DownloadError {
    fn from(error: io::Error) -> DownloadError {
        DownloadError::Disk(error)
    }
}

struct Curl(Child);

impl Drop for Curl {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub struct Download<'d> {
    pub source: &'d ModelSource,
    pub folder: &'d Path,
    pub is_wanted: &'d dyn Fn() -> bool,
    pub progress: &'d dyn Fn(u64),
}

impl Download<'_> {
    pub fn run(&self) -> Result<(), DownloadError> {
        create_private_folder(self.folder)?;
        self.check_space()?;
        for file in self.source.files() {
            if size(&self.folder.join(&file.name)) != file.bytes {
                self.get(file)?;
            }
        }
        Ok(())
    }

    fn check_space(&self) -> Result<(), DownloadError> {
        let left = self
            .source
            .bytes()
            .saturating_sub(self.source.done_in(self.folder));
        let free = free_space(self.folder)?;
        if free < left {
            return Err(DownloadError::NoSpace { needed: left, free });
        }
        Ok(())
    }

    fn get(&self, file: &ModelFile) -> Result<(), DownloadError> {
        let part = part_of(self.folder, file);
        if size(&part) > file.bytes {
            remove(&part)?;
        }
        if size(&part) < file.bytes {
            self.get_the_rest(file, &part)?;
        }
        if sha256(&part)? != file.sha256 {
            remove(&part)?;
            return Err(DownloadError::AnotherFile(file.name.clone()));
        }
        fs::rename(&part, self.folder.join(&file.name))?;
        Ok(())
    }

    fn get_the_rest(&self, file: &ModelFile, part: &Path) -> Result<(), DownloadError> {
        let mut curl = Curl(self.source.curl(file, part).spawn()?);
        let status = loop {
            if !(self.is_wanted)() {
                return Err(DownloadError::Stopped);
            }
            (self.progress)(self.source.done_in(self.folder));
            if let Some(status) = curl.0.try_wait()? {
                break status;
            }
            thread::sleep(LOOK_EVERY);
        };
        match status.code() {
            Some(0) if size(part) == file.bytes => Ok(()),
            Some(0) => {
                remove(part)?;
                Err(DownloadError::AnotherFile(file.name.clone()))
            }
            Some(CURL_HTTP_ERROR) => Err(DownloadError::Refused),
            Some(CURL_WRITE_ERROR) => Err(io::Error::from(io::ErrorKind::StorageFull).into()),
            _ => Err(self.cut_off()),
        }
    }

    fn cut_off(&self) -> DownloadError {
        DownloadError::Connection {
            done: self.source.done_in(self.folder),
            total: self.source.bytes(),
        }
    }
}

fn part_of(folder: &Path, file: &ModelFile) -> PathBuf {
    folder.join(format!("{}.{PART}", file.name))
}

fn size(path: &Path) -> u64 {
    fs::metadata(path).map_or(0, |found| found.len())
}

fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn sha256(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; HASH_BUFFER];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODELS: &str = include_str!("../../../../assets/models/models.sha256");

    #[test]
    fn the_files_are_the_ones_of_the_release() {
        let source = ModelSource::release();
        for file in source.files() {
            let line = format!("{}  {}", file.sha256, file.name);
            assert!(MODELS.lines().any(|known| known == line), "{line}");
        }
        assert_eq!(source.bytes(), 624_951_244);
    }

    #[test]
    fn the_errors_say_how_far_it_got_and_what_is_missing() {
        let cut_off = DownloadError::Connection {
            done: 210_900_000,
            total: 624_951_244,
        };
        assert_eq!(
            cut_off.to_string(),
            "The connection stopped at 210 of 625 MB."
        );
        let no_space = DownloadError::NoSpace {
            needed: 624_951_244,
            free: 340_000_000,
        };
        assert_eq!(
            no_space.to_string(),
            "It needs 0.7 GB, and your disk has 0.3 GB free."
        );
    }
}
