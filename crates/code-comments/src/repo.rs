use std::path::Path;
use std::process::Command;

use crate::check::SourceFile;

pub fn files(root: &Path) -> Result<Vec<SourceFile>, String> {
    paths(root)?
        .into_iter()
        .filter(|path| is_a_file_and_not_a_link(&root.join(path)))
        .map(|path| {
            let bytes =
                std::fs::read(root.join(&path)).map_err(|error| format!("{path}: {error}"))?;
            Ok(SourceFile { path, bytes })
        })
        .collect()
}

fn is_a_file_and_not_a_link(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|about| about.is_file())
}

fn paths(root: &Path) -> Result<Vec<String>, String> {
    let output = Command::new("git")
        .args([
            "ls-files",
            "-z",
            "--deduplicate",
            "--cached",
            "--others",
            "--exclude-standard",
        ])
        .current_dir(root)
        .output()
        .map_err(|error| format!("git didn't start: {error}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    let list = String::from_utf8(output.stdout).map_err(|error| error.to_string())?;
    Ok(list.split_terminator('\0').map(str::to_string).collect())
}
