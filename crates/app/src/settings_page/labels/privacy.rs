use crate::tako_home::sizes::Part;

pub const SHOW_IN_FINDER: &str = "Show in Finder";
pub const COUNTING: &str = "Counting…";
pub const REBUILD: &str = "Rebuild";
pub const REBUILDING: &str = "Rebuilding…";
pub const SEARCH_STILL_WORKS: &str = "Search still works while this runs.";
pub const FILEVAULT_IS_ON: &str = "✓ On";
pub const FILEVAULT_IS_OFF: &str = "FileVault is off, so anyone with your Mac can read your files.";
pub const TAKO_ENCRYPTS_NOTHING: &str = "tako relies on FileVault, and encrypts nothing itself.";
pub const TAKO_CANT_TELL: &str = "tako can't tell";
pub const OPEN_SYSTEM_SETTINGS: &str = "Open System Settings";
pub const YOUR_MAC: &str = "Your Mac";
pub const YOUR_PROMPTS_AND_CODE: &str = "Your prompts and code";
pub const EACH_PROVIDER: &str = "Each agent's provider";
pub const NO_AGENT: &str = "tako found no agent.";
pub const THE_ERROR: &str = "The error";
pub const WHAT_THE_AGENT_GETS: &str = "What the agent gets";

const THOUSAND: f64 = 1000.;
const NEEDS_NO_TENTHS: f64 = 10.;

pub fn part(part: Part) -> &'static str {
    match part {
        Part::Worktrees => "Worktrees",
        Part::Sessions => "Sessions",
        Part::Agents => "Agents",
        Part::Notes => "Notes",
        Part::EverythingElse => "Everything else",
    }
}

pub fn not_rebuilt(reason: &str) -> String {
    format!("tako couldn't rebuild them: {reason}")
}

pub fn size(bytes: u64) -> String {
    let mut size = bytes as f64;
    let mut unit = "bytes";
    for larger in ["KB", "MB", "GB", "TB"] {
        if size < THOUSAND {
            break;
        }
        size /= THOUSAND;
        unit = larger;
    }
    if matches!(unit, "bytes" | "KB") || size >= NEEDS_NO_TENTHS {
        format!("{size:.0} {unit}")
    } else {
        format!("{size:.1} {unit}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_size_counts_in_thousands_like_finder() {
        for (bytes, shown) in [
            (12, "12 bytes"),
            (48_200, "48 KB"),
            (3_400_000, "3.4 MB"),
            (460_000_000, "460 MB"),
            (2_100_000_000, "2.1 GB"),
        ] {
            assert_eq!(size(bytes), shown);
        }
    }
}
