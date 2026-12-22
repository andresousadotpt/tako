use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use gpui::App;

const ONLY_SHOWN_BY_AN_APP: [&str; 17] = [
    "avif", "bmp", "gif", "heic", "icns", "ico", "jpeg", "jpg", "m4a", "mov", "mp3", "mp4", "pdf",
    "png", "tiff", "wav", "webp",
];
const ANYONE_CAN_RUN_IT: u32 = 0o111;

pub fn open(path: &Path, cx: &App) {
    if is_only_shown(path) {
        cx.open_with_system(path);
    } else {
        cx.reveal_path(path);
    }
}

fn is_only_shown(path: &Path) -> bool {
    let has_a_known_kind = path.extension().is_some_and(|extension| {
        ONLY_SHOWN_BY_AN_APP
            .iter()
            .any(|known| extension.eq_ignore_ascii_case(known))
    });
    let is_a_plain_file = path.symlink_metadata().is_ok_and(|metadata| {
        metadata.is_file() && metadata.permissions().mode() & ANYONE_CAN_RUN_IT == 0
    });
    has_a_known_kind && is_a_plain_file
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::symlink;

    use super::*;

    #[test]
    fn a_file_that_could_run_never_opens() {
        let folder = tempfile::tempdir().unwrap();
        let file = |name: &str, mode: u32| {
            let path = folder.path().join(name);
            fs::write(&path, "a").unwrap();
            fs::set_permissions(&path, PermissionsExt::from_mode(mode)).unwrap();
            path
        };
        assert!(is_only_shown(&file("icon.png", 0o644)));
        assert!(is_only_shown(&file("ICON.PNG", 0o644)));
        assert!(!is_only_shown(&file("run.png", 0o755)));
        assert!(!is_only_shown(&file("run.command", 0o644)));
        assert!(!is_only_shown(&file("run", 0o755)));
        assert!(!is_only_shown(&file("page.html", 0o644)));
        let link = folder.path().join("link.png");
        symlink("run", &link).unwrap();
        assert!(!is_only_shown(&link));
        fs::create_dir(folder.path().join("app.png")).unwrap();
        assert!(!is_only_shown(&folder.path().join("app.png")));
    }
}
