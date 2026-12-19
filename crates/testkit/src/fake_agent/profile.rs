use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FakeAgentProfile {
    pub path: PathBuf,
    pub command: PathBuf,
    pub args: Vec<String>,
    pub sha256: String,
}

impl FakeAgentProfile {
    pub fn write(home: &Path, program: &Path, script: &Path) -> io::Result<FakeAgentProfile> {
        let profile = FakeAgentProfile {
            path: home.join("agents").join("fake.yaml"),
            command: program.to_path_buf(),
            args: vec![script.display().to_string()],
            sha256: sha256_of(program)?,
        };
        fs::create_dir_all(home.join("agents"))?;
        fs::write(&profile.path, profile.yaml())?;
        Ok(profile)
    }

    fn yaml(&self) -> String {
        let args: Vec<String> = self.args.iter().map(|arg| quoted(arg)).collect();
        format!(
            "name: fake\nstart:\n    command: {}\n    args: [{}]\n    sha256: {}\n",
            quoted(&self.command.display().to_string()),
            args.join(", "),
            quoted(&self.sha256)
        )
    }
}

fn quoted(text: &str) -> String {
    serde_json::to_string(text).expect("a string always turns into JSON")
}

fn sha256_of(path: &Path) -> io::Result<String> {
    let digest = Sha256::digest(fs::read(path)?);
    Ok(digest.iter().map(|byte| format!("{byte:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;
    use crate::TempHome;

    #[derive(Deserialize)]
    struct Profile {
        name: String,
        start: Start,
    }

    #[derive(Deserialize)]
    struct Start {
        command: PathBuf,
        args: Vec<String>,
        sha256: String,
    }

    #[test]
    fn writes_a_profile_that_points_at_the_program_and_script() {
        let home = TempHome::new();
        let program = home.path().join("fake agent \"v1\"");
        fs::write(&program, b"abc").unwrap();
        let script = Path::new("/scripts/every-step.yaml");
        let written = FakeAgentProfile::write(home.path(), &program, script).unwrap();
        let profile: Profile =
            serde_saphyr::from_str(&fs::read_to_string(&written.path).unwrap()).unwrap();
        assert_eq!(written.path, home.path().join("agents/fake.yaml"));
        assert_eq!(profile.name, "fake");
        assert_eq!(profile.start.command, program);
        assert_eq!(profile.start.args, ["/scripts/every-step.yaml"]);
        assert_eq!(
            profile.start.sha256,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
