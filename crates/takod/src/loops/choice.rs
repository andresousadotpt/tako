use tako_protocol::storage::RepoId;
use tako_protocol::task::{LoopChoice, LoopLevel, LoopSource};

pub const AUTO: &str = "auto";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Defaults {
    pub session: Option<String>,
    pub repos: Vec<(RepoId, Option<String>)>,
    pub you: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub runs: String,
    pub levels: Vec<LoopLevel>,
    pub prompt: String,
}

impl Choice {
    pub fn is_for_this_task(&self) -> bool {
        let task = |level: &LoopLevel| level.from == LoopSource::Task && level.name.is_some();
        self.levels.iter().any(task)
    }

    pub fn shown(&self) -> LoopChoice {
        LoopChoice {
            runs: self.runs.clone(),
            levels: self.levels.clone(),
        }
    }

    pub fn is_auto(&self) -> bool {
        self.runs == AUTO
    }

    pub fn auto_picks(self, name: &str) -> Choice {
        Choice {
            runs: name.to_string(),
            ..self
        }
    }
}

pub fn picked_for_this_task(before: LoopChoice, name: &str) -> LoopChoice {
    let mut levels = before.levels;
    for level in &mut levels {
        if level.from == LoopSource::Task {
            level.name = Some(name.to_string());
        }
    }
    LoopChoice {
        runs: name.to_string(),
        levels,
    }
}

pub fn choose(prompt: &str, defaults: Defaults, is_a_loop: impl Fn(&str) -> bool) -> Choice {
    let named = named_first(prompt).filter(|(name, _)| *name == AUTO || is_a_loop(name));
    let (task, prompt) = match named {
        Some((name, rest)) => (Some(name.to_string()), rest),
        None => (None, prompt),
    };
    let repo = defaults
        .repos
        .into_iter()
        .find_map(|(repo, name)| Some((repo, name?)));
    let (repo, repo_loop) = repo.unzip();
    let yours = defaults.you.unwrap_or_else(|| AUTO.to_string());
    let levels = vec![
        level(LoopSource::Task, task),
        level(LoopSource::Session, defaults.session),
        LoopLevel {
            repo,
            ..level(LoopSource::Repo, repo_loop)
        },
        level(LoopSource::You, Some(yours.clone())),
    ];
    let first_set = levels.iter().find_map(|level| level.name.clone());
    Choice {
        runs: first_set.unwrap_or(yours),
        levels,
        prompt: prompt.to_string(),
    }
}

fn named_first(prompt: &str) -> Option<(&str, &str)> {
    let after_slash = prompt.trim_start().strip_prefix('/')?;
    let end = after_slash
        .find(char::is_whitespace)
        .unwrap_or(after_slash.len());
    let (name, rest) = after_slash.split_at(end);
    Some((name, rest.trim_start()))
}

fn level(from: LoopSource, name: Option<String>) -> LoopLevel {
    LoopLevel {
        from,
        name,
        repo: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo(name: &str) -> RepoId {
        RepoId(format!("github.com/example/{name}"))
    }

    fn every_level() -> Defaults {
        Defaults {
            session: Some("refactor".to_string()),
            repos: vec![
                (repo("web"), None),
                (repo("api"), Some("careful".to_string())),
                (repo("ios"), Some("urgent".to_string())),
            ],
            you: Some("feature".to_string()),
        }
    }

    fn choose_from(prompt: &str, defaults: Defaults) -> Choice {
        choose(prompt, defaults, |name| name == "debug")
    }

    #[test]
    fn a_task_can_ask_for_auto_instead_of_your_default() {
        let choice = choose_from("/auto It crashes", every_level());
        assert!(choice.is_auto() && choice.is_for_this_task());
        assert_eq!(choice.prompt, "It crashes");
    }

    #[test]
    fn the_first_level_that_is_set_wins() {
        let without_session = Defaults {
            session: None,
            ..every_level()
        };
        let only_you = Defaults {
            repos: Vec::new(),
            ..without_session.clone()
        };
        let cases = [
            ("/debug It crashes", every_level(), "debug"),
            ("It crashes", every_level(), "refactor"),
            ("It crashes", without_session, "careful"),
            ("It crashes", only_you, "feature"),
            ("It crashes", Defaults::default(), AUTO),
        ];

        for (prompt, defaults, runs) in cases {
            assert_eq!(choose_from(prompt, defaults).runs, runs);
        }
    }

    #[test]
    fn auto_in_the_session_beats_the_repo() {
        let defaults = Defaults {
            session: Some(AUTO.to_string()),
            ..every_level()
        };

        assert!(choose_from("It crashes", defaults).is_auto());
    }

    #[test]
    fn a_named_loop_leaves_the_prompt() {
        let cases = [
            ("/debug It crashes", "It crashes"),
            ("  /debug\nIt crashes\n  at start", "It crashes\n  at start"),
            ("/debug", ""),
        ];

        for (prompt, left) in cases {
            let choice = choose_from(prompt, Defaults::default());
            assert_eq!(
                (choice.runs.as_str(), choice.prompt.as_str()),
                ("debug", left)
            );
        }
    }

    #[test]
    fn a_name_that_no_loop_has_stays_in_the_prompt() {
        for prompt in [
            "/review the diff",
            "/debugger",
            "/",
            "/ debug",
            "Look at /debug",
            "/usr/bin/env fails",
        ] {
            let choice = choose_from(prompt, Defaults::default());
            assert_eq!((choice.is_auto(), choice.prompt.as_str()), (true, prompt));
        }
    }

    #[test]
    fn your_level_says_auto_until_you_change_it() {
        let levels = choose_from("It crashes", Defaults::default()).levels;

        let set: Vec<_> = levels.iter().map(|level| level.name.as_deref()).collect();
        assert_eq!(set, [None, None, None, Some(AUTO)]);
    }

    #[test]
    fn each_level_says_what_it_sets() {
        let levels = choose_from("It crashes", every_level()).levels;

        let set: Vec<_> = levels
            .iter()
            .map(|level| (level.from, level.name.as_deref(), level.repo.clone()))
            .collect();
        assert_eq!(
            set,
            [
                (LoopSource::Task, None, None),
                (LoopSource::Session, Some("refactor"), None),
                (LoopSource::Repo, Some("careful"), Some(repo("api"))),
                (LoopSource::You, Some("feature"), None),
            ]
        );
    }
}
