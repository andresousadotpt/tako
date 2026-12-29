use std::path::Path;

use super::submodules::gitlinks;
use super::{Git, GitError, fields};

const ADD: [&str; 2] = ["add", "--all"];
const PATHS: [&str; 2] = ["--pathspec-from-file=-", "--pathspec-file-nul"];
const EVERYTHING: &str = ".";
const LEFT_OUT: &str = ":(top,exclude,literal)";
const UPDATE_SUBMODULES: [&str; 7] = [
    "update-index",
    "--add",
    "--remove",
    "--replace",
    "--ignore-skip-worktree-entries",
    "-z",
    "--stdin",
];

#[derive(Debug, PartialEq, Eq)]
pub struct Step {
    pub args: Vec<&'static str>,
    pub input: Vec<u8>,
}

pub fn of_everything(
    git: &Git,
    worktree: &Path,
    options: &[&'static str],
) -> Result<Vec<Step>, GitError> {
    let submodules: Vec<String> = gitlinks(git, worktree)?
        .into_iter()
        .map(|gitlink| gitlink.path)
        .collect();
    let left_out: Vec<String> = submodules
        .iter()
        .map(|path| format!("{LEFT_OUT}{path}"))
        .collect();
    let paths = [EVERYTHING]
        .into_iter()
        .chain(left_out.iter().map(String::as_str));
    let mut steps = vec![Step {
        args: [&ADD[..], options, &PATHS].concat(),
        input: fields::joined(paths),
    }];
    if !submodules.is_empty() {
        steps.push(Step {
            args: UPDATE_SUBMODULES.to_vec(),
            input: fields::joined(submodules.iter().map(String::as_str)),
        });
    }
    Ok(steps)
}
