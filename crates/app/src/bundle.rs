use std::env;
use std::path::{Path, PathBuf};

const CLI_IN_BUNDLE: &str = "Contents/MacOS/tako";

pub fn app_bundle() -> Option<PathBuf> {
    env::current_exe().ok().and_then(|exe| bundle_of(&exe))
}

pub fn bundle_of(executable: &Path) -> Option<PathBuf> {
    let macos = executable
        .parent()
        .filter(|folder| named(folder, "MacOS"))?;
    let contents = macos.parent().filter(|folder| named(folder, "Contents"))?;
    let bundle = contents.parent()?;
    let is_app = bundle
        .extension()
        .is_some_and(|extension| extension == "app");
    is_app.then(|| bundle.to_path_buf())
}

pub fn cli_in(bundle: &Path) -> PathBuf {
    bundle.join(CLI_IN_BUNDLE)
}

fn named(folder: &Path, name: &str) -> bool {
    folder
        .file_name()
        .is_some_and(|folder_name| folder_name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_bundle_of_an_app_executable() {
        let exe = Path::new("/Applications/tako.app/Contents/MacOS/tako-app");
        assert_eq!(
            bundle_of(exe),
            Some(PathBuf::from("/Applications/tako.app"))
        );
    }

    #[test]
    fn a_cargo_build_has_no_bundle() {
        assert_eq!(
            bundle_of(Path::new("/work/tako/target/debug/tako-app")),
            None
        );
        assert_eq!(bundle_of(Path::new("/work/Contents/MacOS/tako-app")), None);
    }

    #[test]
    fn the_cli_sits_next_to_the_app_executable() {
        let cli = cli_in(Path::new("/Applications/tako.app"));
        assert_eq!(
            cli,
            PathBuf::from("/Applications/tako.app/Contents/MacOS/tako")
        );
    }
}
