use std::fs::{self, DirBuilder};
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::Path;

use crate::agents::start::StartPlan;
use crate::layout::FOLDER_MODE;
use crate::sandbox_rules::TMP_FOLDER;

pub const TMP_SLOT: &str = "{tmp}";

pub fn create(folder: &Path) -> io::Result<()> {
    DirBuilder::new()
        .recursive(true)
        .mode(FOLDER_MODE)
        .create(folder)
}

pub fn with_its_own_tmp(mut plan: StartPlan, folder: &Path) -> io::Result<StartPlan> {
    let tmp = folder.join(TMP_FOLDER);
    for (_, value) in &mut plan.env {
        let filled = value
            .to_str()
            .filter(|text| text.contains(TMP_SLOT))
            .map(|text| text.replace(TMP_SLOT, &tmp.to_string_lossy()));
        if let Some(filled) = filled {
            create(&tmp)?;
            *value = filled.into();
        }
    }
    Ok(plan)
}

pub fn remove(folder: &Path) {
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            tracing::warn!(%error, folder = %folder.display(), "can't delete an arm's temp folder");
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::MetadataExt;

    use super::*;

    fn plan_with(name: &str, value: &str) -> StartPlan {
        StartPlan {
            program: "fake".into(),
            args: Vec::new(),
            env: vec![(name.to_string(), value.into())],
            meta: serde_json::Map::new(),
        }
    }

    #[test]
    fn an_agent_can_have_a_tmp_of_its_own() {
        let folder = tempfile::tempdir().unwrap();
        let plan = with_its_own_tmp(plan_with("TMPDIR", TMP_SLOT), folder.path()).unwrap();
        let tmp = folder.path().join("tmp");
        assert_eq!(plan.env, [("TMPDIR".to_string(), tmp.clone().into())]);
        assert!(tmp.is_dir());
    }

    #[test]
    fn without_the_slot_nothing_changes() {
        let folder = tempfile::tempdir().unwrap();
        let plan = with_its_own_tmp(plan_with("A", "b"), folder.path()).unwrap();
        assert_eq!(plan, plan_with("A", "b"));
        assert!(!folder.path().join("tmp").exists());
    }

    #[test]
    fn makes_a_private_folder_and_deletes_it() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("tako/arms/fake-1");
        create(&folder).unwrap();
        assert_eq!(fs::metadata(&folder).unwrap().mode() & 0o777, FOLDER_MODE);
        assert_eq!(
            fs::metadata(temp.path().join("tako")).unwrap().mode() & 0o777,
            FOLDER_MODE
        );
        remove(&folder);
        assert!(!folder.exists());
        remove(&folder);
    }
}
