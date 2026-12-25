use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use tempfile::TempDir;

use super::hooks::{self, Hooks};
use super::{CHECKOUT_LIMIT, Extra, Git, GitError, text};

const NOWHERE: &str = "/dev/null";
const MESSAGE: &str = "First commit";
const REFLOG: &str = "commit (initial): First commit";
const ONLY_IF_NEW: &str = "";
const LINE_ENDINGS: [&str; 2] = ["core.autocrlf", "core.eol"];
const FIRST_BRANCH: &str = "init.defaultBranch";
const HASH: &str = "extensions.objectformat";
const NO_GUESS: [&str; 2] = ["-c", "user.useConfigOnly=true"];
const PLAIN_FILE: &str = "100644";
const GITIGNORE: &str = ".gitignore";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct You {
    name: String,
    email: String,
}

pub struct NewRepo {
    git: Git,
    folder: PathBuf,
    git_folder: PathBuf,
    options: Vec<String>,
    hooks_off: Vec<(String, String)>,
}

pub struct EmptyRepo {
    place: TempDir,
}

impl EmptyRepo {
    pub fn make(git: &Git) -> Result<EmptyRepo, GitError> {
        let place = tempfile::tempdir().map_err(GitError::Files)?;
        let path = place.path().to_string_lossy().into_owned();
        let init = ["init", "--quiet", "--template=", &path];
        git.clone()
            .with_only_these_settings()
            .read(place.path(), &init)?;
        Ok(EmptyRepo { place })
    }

    pub fn git_folder(&self) -> PathBuf {
        self.place.path().join(".git")
    }
}

pub fn files(
    git: &Git,
    git_folder: &Path,
    folder: &Path,
    never: &[&str],
) -> Result<Vec<PathBuf>, GitError> {
    let git = git.clone().with_store(git_folder, folder);
    let mut args = vec![
        "ls-files",
        "--cached",
        "--others",
        "--exclude-standard",
        "-z",
    ];
    for pattern in never {
        args.extend(["-x", pattern]);
    }
    let extra = Extra {
        limit: Some(CHECKOUT_LIMIT),
        ..Extra::default()
    };
    Ok(paths(&git.read_with(folder, &args, extra)?))
}

pub fn you(git: &Git, git_folder: &Path, folder: &Path) -> Result<Option<You>, GitError> {
    let git = git.clone().with_store(git_folder, folder);
    let [flag, setting] = NO_GUESS;
    match git.read_line(folder, &[flag, setting, "var", "GIT_AUTHOR_IDENT"]) {
        Ok(line) => Ok(you_in(&line)),
        Err(GitError::Failed { .. }) => Ok(None),
        Err(error) => Err(error),
    }
}

fn you_in(line: &str) -> Option<You> {
    let (person, _) = line.rsplit_once('>')?;
    let (name, email) = person.rsplit_once('<')?;
    let you = You {
        name: name.trim().to_string(),
        email: email.trim().to_string(),
    };
    (!you.name.is_empty() && !you.email.is_empty()).then_some(you)
}

fn setting(git: &Git, folder: &Path, name: &str) -> Result<Option<String>, GitError> {
    let lines = git.read_lines(folder, &["config", "--get", name])?;
    Ok(lines.and_then(|lines| lines.into_iter().next_back()))
}

impl Git {
    fn with_only_these_settings(self) -> Git {
        let mut git = self.with_no_settings();
        let nowhere = || OsString::from(NOWHERE);
        git.own_env
            .extend([("HOME", nowhere()), ("XDG_CONFIG_HOME", nowhere())]);
        git
    }
}

impl NewRepo {
    pub fn make(
        git: &Git,
        folder: &Path,
        place: &Path,
        existing: Option<&Path>,
    ) -> Result<NewRepo, GitError> {
        let yours = match existing {
            Some(existing) => git.clone().with_store(existing, folder),
            None => git.clone(),
        };
        let mut options: Vec<String> = Hooks::Off
            .options()
            .iter()
            .map(ToString::to_string)
            .collect();
        for name in LINE_ENDINGS {
            if let Some(value) = setting(&yours, folder, name)? {
                options.extend(["-c".to_string(), format!("{name}={value}")]);
            }
        }
        let hooks_off = match existing {
            Some(_) => hooks::set_in_the_config_off(&yours, folder)?,
            None => Vec::new(),
        };
        let own = git.clone().with_only_these_settings();
        let mut init = options.clone();
        if let Some(branch) = setting(&yours, folder, FIRST_BRANCH)? {
            init.extend(["-c".to_string(), format!("{FIRST_BRANCH}={branch}")]);
        }
        init.extend(["init", "--quiet", "--template="].map(str::to_string));
        if existing.is_some()
            && let Some(hash) = setting(&yours, folder, HASH)?
        {
            init.push(format!("--object-format={hash}"));
        }
        let place = place.to_string_lossy().into_owned();
        init.push(place.clone());
        own.read(folder, &as_args(&init))?;
        let git_folder = Path::new(&place).join(".git");
        Ok(NewRepo {
            git: own.with_store(&git_folder, folder),
            folder: folder.to_path_buf(),
            git_folder,
            options,
            hooks_off,
        })
    }

    pub fn git_folder(&self) -> &Path {
        &self.git_folder
    }

    pub fn add(&self, files: &[PathBuf]) -> Result<(), GitError> {
        let input = files
            .iter()
            .flat_map(|path| path.as_os_str().as_bytes().iter().copied().chain([0]))
            .collect();
        self.run(
            &["update-index", "--add", "-z", "--stdin"],
            Some(input),
            &[],
        )
        .map(drop)
    }

    pub fn add_gitignore(&self, bytes: &[u8]) -> Result<(), GitError> {
        let hash = ["hash-object", "-w", "--stdin", "--path", GITIGNORE];
        let hash = text(&self.run(&hash, Some(bytes.to_vec()), &[])?);
        let add = [
            "update-index",
            "--add",
            "--cacheinfo",
            PLAIN_FILE,
            &hash,
            GITIGNORE,
        ];
        self.run(&add, None, &[]).map(drop)
    }

    pub fn added(&self) -> Result<Vec<PathBuf>, GitError> {
        Ok(paths(&self.run(&["ls-files", "-z"], None, &[])?))
    }

    pub fn commit(&self, you: &You) -> Result<String, GitError> {
        let tree = text(&self.run(&["write-tree"], None, &[])?);
        let commit = ["commit-tree", &tree, "-m", MESSAGE];
        Ok(text(&self.run(&commit, None, &you.as_env())?))
    }

    pub fn set_head(&self, commit: &str, you: &You) -> Result<(), GitError> {
        self.set_head_with(&self.git, commit, you)
    }

    pub fn set_head_of(&self, existing: &Path, commit: &str, you: &You) -> Result<(), GitError> {
        let git = self.git.clone().with_store(existing, &self.folder);
        self.set_head_with(&git, commit, you)
    }

    fn set_head_with(&self, git: &Git, commit: &str, you: &You) -> Result<(), GitError> {
        let set = ["update-ref", "-m", REFLOG, "HEAD", commit, ONLY_IF_NEW];
        let hooks_off = self.hooks_off.iter();
        let hooks_off = hooks_off.map(|(name, value)| (name.as_str(), OsStr::new(value)));
        let env: Vec<(&str, &OsStr)> = you.as_env().into_iter().chain(hooks_off).collect();
        self.run_with(git, &set, None, &env).map(drop)
    }

    fn run(
        &self,
        args: &[&str],
        input: Option<Vec<u8>>,
        env: &[(&str, &OsStr)],
    ) -> Result<Vec<u8>, GitError> {
        self.run_with(&self.git, args, input, env)
    }

    fn run_with(
        &self,
        git: &Git,
        args: &[&str],
        input: Option<Vec<u8>>,
        env: &[(&str, &OsStr)],
    ) -> Result<Vec<u8>, GitError> {
        let extra = Extra {
            env,
            input,
            limit: Some(CHECKOUT_LIMIT),
        };
        let with_options = [as_args(&self.options), args.to_vec()].concat();
        git.read_with(&self.folder, &with_options, extra)
    }
}

impl You {
    fn as_env(&self) -> [(&str, &OsStr); 4] {
        let (name, email) = (OsStr::new(&self.name), OsStr::new(&self.email));
        [
            ("GIT_AUTHOR_NAME", name),
            ("GIT_AUTHOR_EMAIL", email),
            ("GIT_COMMITTER_NAME", name),
            ("GIT_COMMITTER_EMAIL", email),
        ]
    }
}

fn as_args(args: &[String]) -> Vec<&str> {
    args.iter().map(String::as_str).collect()
}

fn paths(printed: &[u8]) -> Vec<PathBuf> {
    printed
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
        .map(|path| PathBuf::from(OsString::from_vec(path.to_vec())))
        .collect()
}
