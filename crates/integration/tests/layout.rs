use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use tako_integration::TestTakod;
use tako_testkit::TempHome;

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().mode() & 0o777
}

#[test]
fn a_fresh_home_gets_the_full_layout() {
    let takod = TestTakod::start();
    let home = takod.home();
    for folder in takod::FOLDERS {
        let path = home.join(folder);
        assert!(path.is_dir(), "{folder} is missing");
        assert_eq!(mode(&path), 0o700, "{folder}");
    }
    let mcp = home.join(takod::MCP_FILE);
    let settings = home.join(takod::SETTINGS_FILE);
    assert_eq!(fs::read_to_string(&mcp).unwrap(), takod::NEW_MCP);
    assert_eq!(fs::read_to_string(&settings).unwrap(), takod::NEW_SETTINGS);
    assert_eq!(mode(&mcp), 0o600);
    assert_eq!(mode(&settings), 0o600);
}

#[test]
fn an_existing_home_keeps_every_file_byte_for_byte() {
    let home = TempHome::new();
    let files = [
        (takod::SETTINGS_FILE, "# mine\nappearance: dark\n"),
        (takod::MCP_FILE, "{\"mcpServers\": {\"docs\": {}}}\n"),
        ("notes/idea.md", "---\ntitle: Idea\n---\nBody\n"),
    ];
    fs::create_dir(home.path().join("notes")).unwrap();
    for (name, text) in files {
        fs::write(home.path().join(name), text).unwrap();
    }
    let takod = TestTakod::start_in(home, |_| {});
    for (name, text) in files {
        assert_eq!(fs::read_to_string(takod.home().join(name)).unwrap(), text);
    }
}
