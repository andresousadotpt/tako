use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use gpui::{App, AppContext, Global, Task};

use crate::bundle;

pub const LINK: &str = "/usr/local/bin/tako";

const OSASCRIPT: &str = "/usr/bin/osascript";
const ADMIN_PROMPT: &str = "tako wants to add the tako command to /usr/local/bin.";
const USER_CANCELED: &str = "(-128)";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Installed {
    Now,
    Already,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallError {
    NotInBundle,
    Canceled,
    Failed(String),
}

impl fmt::Display for InstallError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            InstallError::NotInBundle => {
                formatter.write_str("Install CLI works only when tako runs from tako.app.")
            }
            InstallError::Canceled => formatter.write_str("You canceled the install."),
            InstallError::Failed(reason) => write!(formatter, "The install failed: {reason}"),
        }
    }
}

pub trait CommandLink: Send + Sync {
    fn is_there(&self) -> bool;
    fn make(&self) -> Result<Installed, InstallError>;
}

struct MacLink {
    app_bundle: Option<PathBuf>,
}

impl CommandLink for MacLink {
    fn is_there(&self) -> bool {
        self.app_bundle
            .as_deref()
            .is_some_and(|app| links_to(Path::new(LINK), &bundle::cli_in(app)))
    }

    fn make(&self) -> Result<Installed, InstallError> {
        install(self.app_bundle.as_deref())
    }
}

struct Link(Arc<dyn CommandLink>);

impl Global for Link {}

#[cfg(test)]
pub fn use_link(link: Arc<dyn CommandLink>, cx: &mut App) {
    cx.set_global(Link(link));
}

fn link(cx: &App) -> Arc<dyn CommandLink> {
    match cx.try_global::<Link>() {
        Some(link) => Arc::clone(&link.0),
        None => Arc::new(MacLink {
            app_bundle: bundle::app_bundle(),
        }),
    }
}

pub fn is_installed(cx: &App) -> bool {
    link(cx).is_there()
}

pub fn install_in_background(cx: &App) -> Task<Result<Installed, InstallError>> {
    let link = link(cx);
    cx.background_spawn(async move { link.make() })
}

fn install(app_bundle: Option<&Path>) -> Result<Installed, InstallError> {
    let app_bundle = app_bundle.ok_or(InstallError::NotInBundle)?;
    let cli = bundle::cli_in(app_bundle);
    if links_to(Path::new(LINK), &cli) {
        return Ok(Installed::Already);
    }
    run_as_admin(&link_script(&cli))?;
    Ok(Installed::Now)
}

pub fn link_script(cli: &Path) -> String {
    let command = format!(
        "mkdir -p /usr/local/bin && ln -sf {} {LINK}",
        shell_quoted(&cli.to_string_lossy())
    );
    format!(
        "do shell script {} with prompt {} with administrator privileges",
        applescript_string(&command),
        applescript_string(ADMIN_PROMPT)
    )
}

fn run_as_admin(script: &str) -> Result<(), InstallError> {
    let output = Command::new(OSASCRIPT)
        .arg("-e")
        .arg(script)
        .output()
        .map_err(|error| InstallError::Failed(error.to_string()))?;
    let error_output = String::from_utf8_lossy(&output.stderr);
    script_outcome(output.status.success(), &error_output)
}

fn script_outcome(succeeded: bool, error_output: &str) -> Result<(), InstallError> {
    if succeeded {
        Ok(())
    } else if error_output.contains(USER_CANCELED) {
        Err(InstallError::Canceled)
    } else {
        Err(InstallError::Failed(error_output.trim().to_string()))
    }
}

fn links_to(link: &Path, target: &Path) -> bool {
    fs::read_link(link).is_ok_and(|current| current == target)
}

fn shell_quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

fn applescript_string(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', r"\\").replace('"', "\\\""))
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    #[test]
    fn the_script_links_the_bundled_cli_as_admin() {
        let script = link_script(Path::new("/Applications/tako.app/Contents/MacOS/tako"));
        assert_eq!(
            script,
            "do shell script \"mkdir -p /usr/local/bin && ln -sf '/Applications/tako.app/Contents/MacOS/tako' /usr/local/bin/tako\" \
             with prompt \"tako wants to add the tako command to /usr/local/bin.\" with administrator privileges"
        );
    }

    #[test]
    fn quotes_and_backslashes_in_the_path_stay_inside_their_strings() {
        let script = link_script(Path::new("/Apps/it's \"tako\"\\.app/Contents/MacOS/tako"));
        assert!(
            script.contains(r#"'/Apps/it'\\''s \"tako\"\\.app/Contents/MacOS/tako'"#),
            "{script}"
        );
    }

    #[test]
    fn without_a_bundle_there_is_nothing_to_link() {
        assert_eq!(install(None), Err(InstallError::NotInBundle));
    }

    #[test]
    fn a_link_to_the_same_cli_is_already_installed() {
        let folder = tempfile::tempdir().unwrap();
        let cli = folder.path().join("tako");
        let link = folder.path().join("link");
        symlink(&cli, &link).unwrap();
        assert!(links_to(&link, &cli));
        assert!(!links_to(&link, &folder.path().join("other")));
        assert!(!links_to(&folder.path().join("missing"), &cli));
    }

    #[test]
    fn a_canceled_admin_prompt_is_not_a_failure() {
        assert_eq!(
            script_outcome(false, "execution error: User canceled. (-128)"),
            Err(InstallError::Canceled)
        );
        assert_eq!(
            script_outcome(false, "ln: /usr/local/bin/tako: Permission denied\n"),
            Err(InstallError::Failed(
                "ln: /usr/local/bin/tako: Permission denied".to_string()
            ))
        );
        assert_eq!(script_outcome(true, ""), Ok(()));
    }
}
