pub const SHIPPED_DENY: [&str; 9] = [
    "run(git push *)",
    "run(gh *)",
    "run(glab *)",
    "run(security *)",
    "read(~/.ssh/**)",
    "read(~/.aws/**)",
    "read(~/.config/gh/**)",
    "read(~/.config/glab-cli/**)",
    "read(~/Library/Application Support/glab-cli/**)",
];

pub const SHIPPED_DENY_FOR_BOTS: [&str; 1] = ["run(git commit *)"];
