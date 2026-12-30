#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShippedFile {
    pub name: &'static str,
    pub text: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShippedProfile {
    pub profile: ShippedFile,
    pub lock: Option<ShippedFile>,
}

pub const SHIPPED: [ShippedProfile; 6] = [
    ShippedProfile {
        profile: ShippedFile {
            name: "claude-code.yaml",
            text: include_str!("../../agents/claude-code.yaml"),
        },
        lock: Some(ShippedFile {
            name: "claude-code.lock.json",
            text: include_str!("../../agents/claude-code.lock.json"),
        }),
    },
    ShippedProfile {
        profile: ShippedFile {
            name: "codex.yaml",
            text: include_str!("../../agents/codex.yaml"),
        },
        lock: Some(ShippedFile {
            name: "codex.lock.json",
            text: include_str!("../../agents/codex.lock.json"),
        }),
    },
    ShippedProfile {
        profile: ShippedFile {
            name: "opencode.yaml",
            text: include_str!("../../agents/opencode.yaml"),
        },
        lock: None,
    },
    ShippedProfile {
        profile: ShippedFile {
            name: "gemini.yaml",
            text: include_str!("../../agents/gemini.yaml"),
        },
        lock: None,
    },
    ShippedProfile {
        profile: ShippedFile {
            name: "antigravity.yaml",
            text: include_str!("../../agents/antigravity.yaml"),
        },
        lock: None,
    },
    ShippedProfile {
        profile: ShippedFile {
            name: "github-copilot.yaml",
            text: include_str!("../../agents/github-copilot.yaml"),
        },
        lock: None,
    },
];
