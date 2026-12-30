use std::fs::{self, Permissions};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use serde_json::Value;
use tako_protocol::arm::{ArmFailed, ArmStarted};
use tako_protocol::method;
use tako_protocol::permission::PermissionAsked;
use tako_testkit::TempHome;

use crate::TestTakod;
use crate::arms::{Arms, arm_of, params};
use crate::chat_model::{ChatModel, prompt_with};
use crate::git::repo_with_readme;
use crate::your_programs::on_your_path;

const SHELL_AND_TOOLS: &str = "/usr/bin:/bin:/usr/sbin:/sbin";
const NODE: &str = "node";
const ALLOW_ONCE: &str = "allow_once";

pub struct YourAgent<'a> {
    pub name: &'a str,
    pub command: &'a str,
    pub env: Vec<(&'a str, String)>,
    pub files: Vec<(&'a str, String)>,
    pub profile: Option<String>,
}

pub struct Outcome {
    pub folder: PathBuf,
    pub asked: Vec<PermissionAsked>,
    pub results: Vec<String>,
    _arms: Arms,
}

impl Outcome {
    pub fn has(&self, file: &str) -> bool {
        self.folder.join(file).exists()
    }

    pub fn asked_kinds(&self) -> Vec<&str> {
        self.asked
            .iter()
            .filter_map(|asked| asked.tool_call["kind"].as_str())
            .collect()
    }
}

impl YourAgent<'_> {
    pub fn run(&self, model: &ChatModel, settings: &str, calls: &[(&str, Value)]) -> Outcome {
        let your_home = tempfile::tempdir().unwrap();
        for (path, text) in &self.files {
            write(&your_home.path().join(path), text);
        }
        let bin = self.with_a_home_of_its_own(your_home.path());
        let home = TempHome::new();
        write(&home.path().join("settings.yaml"), settings);
        if let Some(profile) = &self.profile {
            write(&home.path().join("agents/yours.yaml"), profile);
        }
        let takod = TestTakod::start_in(home, |config| {
            config.agent_env.launch_path = path_with(&bin).into();
            config.agent_env.user_home = Some(your_home.path().to_path_buf());
        });
        let repo = repo_with_readme("# api\n");
        let arms = Arms::open(takod, &[repo.path()]);
        let arm = arms.start(self.name, &prompt_with(calls));
        let started = arms.next_where(|notification| {
            arm_of(notification) == Some(&arm.0)
                && [method::ARM_STARTED, method::ARM_FAILED].contains(&notification.method.as_str())
        });
        if started.method == method::ARM_FAILED {
            panic!("{:?}", params::<ArmFailed>(&started));
        }
        let started: ArmStarted = params(&started);
        model.arm_works_in(started.folder.clone());
        let mut asked = Vec::new();
        loop {
            let next = arms.next_where(|notification| {
                arm_of(notification) == Some(&arm.0)
                    && [
                        method::PERMISSION_ASKED,
                        method::ARM_TURN_ENDED,
                        method::ARM_FAILED,
                    ]
                    .contains(&notification.method.as_str())
            });
            if next.method != method::PERMISSION_ASKED {
                assert_eq!(next.method, method::ARM_TURN_ENDED, "{next:?}");
                break;
            }
            let question: PermissionAsked = params(&next);
            arms.app
                .answer_permission(&question.permission, &allow_once(&question))
                .unwrap();
            asked.push(question);
        }
        Outcome {
            folder: started.folder,
            asked,
            results: model.tool_results(),
            _arms: arms,
        }
    }

    fn with_a_home_of_its_own(&self, home: &Path) -> PathBuf {
        let bin = home.join("bin");
        let exports: String = self
            .env
            .iter()
            .map(|(name, value)| format!("export {name}='{value}'\n"))
            .collect();
        let text = format!(
            "#!/bin/sh\nexport HOME='{}'\n{exports}exec '{}' \"$@\"\n",
            home.display(),
            on_your_path(self.command).display()
        );
        let program = bin.join(self.command);
        write(&program, &text);
        fs::set_permissions(&program, Permissions::from_mode(0o755)).unwrap();
        bin
    }
}

fn allow_once(question: &PermissionAsked) -> String {
    let options = serde_json::to_value(&question.options).unwrap();
    options
        .as_array()
        .into_iter()
        .flatten()
        .find(|option| option["kind"] == ALLOW_ONCE)
        .and_then(|option| option["optionId"].as_str())
        .expect("the agent offers no way to allow it once")
        .to_string()
}

fn path_with(bin: &Path) -> String {
    let node = on_your_path(NODE);
    let node_folder = node.parent().unwrap_or(Path::new("/"));
    format!(
        "{}:{}:{SHELL_AND_TOOLS}",
        bin.display(),
        node_folder.display()
    )
}

fn write(file: &Path, text: &str) {
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}
