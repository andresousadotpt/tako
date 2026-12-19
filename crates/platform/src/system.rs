use std::io;
use std::process::Command;

#[cfg(target_os = "macos")]
const SYSTEM_VERSION_FILE: &str = "/System/Library/CoreServices/SystemVersion.plist";

#[cfg(target_os = "macos")]
const OPEN_COMMAND: &str = "/usr/bin/open";

#[cfg(not(target_os = "macos"))]
const OPEN_COMMAND: &str = "xdg-open";

#[cfg(target_os = "macos")]
pub fn os_version() -> Option<String> {
    let plist = std::fs::read_to_string(SYSTEM_VERSION_FILE).ok()?;
    product_version(&plist)
}

#[cfg(not(target_os = "macos"))]
pub fn os_version() -> Option<String> {
    None
}

pub fn product_version(plist: &str) -> Option<String> {
    let after_key = plist.split_once("<key>ProductVersion</key>")?.1;
    let after_tag = after_key.split_once("<string>")?.1;
    let version = after_tag.split_once("</string>")?.0.trim();
    Some(version.to_string()).filter(|version| !version.is_empty())
}

pub fn open_in_browser(url: &str) -> io::Result<()> {
    let status = Command::new(OPEN_COMMAND).arg(url).status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "{OPEN_COMMAND} stopped with {status}"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLIST: &str = "<dict>\n\t<key>ProductName</key>\n\t<string>macOS</string>\n\t<key>ProductVersion</key>\n\t<string>15.2</string>\n</dict>";

    #[test]
    fn reads_the_product_version() {
        assert_eq!(product_version(PLIST), Some("15.2".to_string()));
    }

    #[test]
    fn a_plist_with_no_version_has_none() {
        assert_eq!(product_version("<dict></dict>"), None);
        assert_eq!(
            product_version("<key>ProductVersion</key><string></string>"),
            None
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn this_mac_has_a_version() {
        assert!(os_version().is_some());
    }
}
