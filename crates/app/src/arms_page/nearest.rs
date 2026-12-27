use std::path::Path;

use tako_protocol::arm_file::{ArmFile, ArmFileContent};
use tako_protocol::definition::DefinitionPlace;
use tako_protocol::loop_file::{LoopFile, LoopFileContent};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rank {
    Repo,
    Yours,
    Shipped,
}

pub trait Definition {
    fn name(&self) -> &str;
    fn place(&self) -> &DefinitionPlace;
    fn is_usable(&self) -> bool;

    fn rank(&self) -> Rank {
        match self.place() {
            DefinitionPlace::Repo { .. } => Rank::Repo,
            DefinitionPlace::Yours { .. } => Rank::Yours,
            DefinitionPlace::Shipped => Rank::Shipped,
        }
    }

    fn runs_in(&self, folder: Option<&Path>) -> bool {
        match self.place() {
            DefinitionPlace::Repo { folder: own, .. } => Some(own.as_path()) == folder,
            DefinitionPlace::Yours { .. } | DefinitionPlace::Shipped => true,
        }
    }
}

impl Definition for ArmFile {
    fn name(&self) -> &str {
        &self.name
    }

    fn place(&self) -> &DefinitionPlace {
        &self.place
    }

    fn is_usable(&self) -> bool {
        matches!(self.content, ArmFileContent::Arm(_))
    }
}

impl Definition for LoopFile {
    fn name(&self) -> &str {
        &self.name
    }

    fn place(&self) -> &DefinitionPlace {
        &self.place
    }

    fn is_usable(&self) -> bool {
        matches!(self.content, LoopFileContent::Loop(_))
    }
}

pub fn nearest<'a, D: Definition>(files: &'a [D], folder: Option<&Path>) -> Vec<&'a D> {
    let here: Vec<&D> = files.iter().filter(|file| file.runs_in(folder)).collect();
    let is_hidden = |file: &D| {
        here.iter().any(|other| {
            other.is_usable() && other.name() == file.name() && other.rank() < file.rank()
        })
    };
    let mut shown: Vec<&D> = here
        .iter()
        .copied()
        .filter(|file| !file.is_usable() || !is_hidden(file))
        .collect();
    shown.sort_by_key(|file| std::cmp::Reverse(file.rank()));
    shown
}
