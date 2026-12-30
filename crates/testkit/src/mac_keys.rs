pub struct MacKey {
    pub keys: &'static str,
    pub action: &'static str,
    pub code: u16,
    pub types: &'static str,
}

const fn key(keys: &'static str, action: &'static str, code: u16, types: &'static str) -> MacKey {
    MacKey {
        keys,
        action,
        code,
        types,
    }
}

pub const MAC_KEYS: [MacKey; 18] = [
    key("shift-f12", "tako::FindUses", 111, "\u{f70f}"),
    key("shift-cmd-m", "tako::ShowProblems", 46, "M"),
    key("f8", "tako::NextProblem", 100, "\u{f70b}"),
    key("shift-f8", "tako::PreviousProblem", 100, "\u{f70b}"),
    key("shift-cmd-o", "tako::ShowSymbols", 31, "O"),
    key("alt-cmd-[", "tako::Fold", 33, "["),
    key("alt-cmd-]", "tako::Unfold", 30, "]"),
    key("cmd-t", "tako::SearchSymbols", 17, "t"),
    key("shift-cmd-f", "tako::SearchText", 3, "F"),
    key("alt-cmd-c", "command_palette::Turn", 8, "c"),
    key("alt-cmd-w", "command_palette::Turn", 13, "w"),
    key("alt-cmd-r", "command_palette::Turn", 15, "r"),
    key("up", "input::MoveUp", 126, "\u{f700}"),
    key("down", "input::MoveDown", 125, "\u{f701}"),
    key("enter", "input::Enter", 36, "\r"),
    key("tab", "input::IndentInline", 48, "\t"),
    key("escape", "input::Escape", 53, "\u{1b}"),
    key("ctrl-space", "tako::ShowCompletion", 49, " "),
];
