use tako_protocol::storage::RepoId;

use super::Change;

const MAX_PROMPT: usize = 300;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Why {
    pub text: String,
    pub repo: Option<RepoId>,
    pub from: WhyFrom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WhyFrom {
    Writer,
    Prompt,
}

pub fn plain_text(text: &str, limit: usize, known_values: &[impl AsRef<str>]) -> Option<String> {
    let redacted = tako_redact::redact(text, known_values);
    let cut: String = redacted.trim().chars().take(limit).collect();
    (!cut.is_empty()).then_some(cut)
}

pub fn of_all(changes: &[&Change], prompt: Option<&str>) -> Vec<Why> {
    let whys: Vec<Option<Why>> = changes.iter().map(|change| of(change, prompt)).collect();
    if let Some(shared) = shared_by_all(&whys) {
        return vec![Why {
            repo: None,
            ..shared.clone()
        }];
    }
    let mut different = Vec::new();
    for why in whys.into_iter().flatten() {
        if !different.contains(&why) {
            different.push(why);
        }
    }
    different
}

fn shared_by_all(whys: &[Option<Why>]) -> Option<&Why> {
    let first = whys.first()?.as_ref()?;
    let is_shared = |why: &Option<Why>| why.as_ref().is_some_and(|why| says_the_same(why, first));
    whys.iter().all(is_shared).then_some(first)
}

fn says_the_same(why: &Why, other: &Why) -> bool {
    why.text == other.text && why.from == other.from
}

fn of(change: &Change, prompt: Option<&str>) -> Option<Why> {
    let written = change.story_file.as_ref().and_then(|file| file.why.clone());
    let (text, from) = match written {
        Some(text) => (text, WhyFrom::Writer),
        None => (first_characters(prompt?)?, WhyFrom::Prompt),
    };
    Some(Why {
        text,
        repo: Some(change.repo.clone()),
        from,
    })
}

fn first_characters(prompt: &str) -> Option<String> {
    plain_text(prompt, MAX_PROMPT, &[] as &[&str])
}

#[cfg(test)]
mod tests {
    use super::super::samples::{change, story_file};
    use super::*;

    fn because(repo: &str, why: &str) -> Change {
        Change {
            story_file: Some(story_file(&format!("why: {why}"))),
            ..change(repo, &["a.rs"])
        }
    }

    fn why(repo: Option<&str>, text: &str, from: WhyFrom) -> Why {
        Why {
            text: text.to_string(),
            repo: repo.map(|repo| RepoId(repo.to_string())),
            from,
        }
    }

    #[test]
    fn one_repo_shows_one_why_with_no_repo() {
        let api = because("api", "Retry");
        assert_eq!(
            of_all(&[&api], Some("Prompt")),
            [why(None, "Retry", WhyFrom::Writer)]
        );
    }

    #[test]
    fn repos_that_say_the_same_share_one_why() {
        let (api, web) = (because("api", "Retry"), because("web", "Retry"));
        assert_eq!(
            of_all(&[&api, &web], None),
            [why(None, "Retry", WhyFrom::Writer)]
        );
    }

    #[test]
    fn whys_that_differ_name_their_repo() {
        let (api, web) = (because("api", "Retry"), because("web", "Show it"));
        let docs = change("docs", &["a.md"]);
        assert_eq!(
            of_all(&[&api, &web, &docs], Some("Add a retry")),
            [
                why(Some("api"), "Retry", WhyFrom::Writer),
                why(Some("web"), "Show it", WhyFrom::Writer),
                why(Some("docs"), "Add a retry", WhyFrom::Prompt),
            ]
        );
        assert_eq!(
            of_all(&[&api, &docs], None),
            [why(Some("api"), "Retry", WhyFrom::Writer)]
        );
    }

    #[test]
    fn two_worktrees_of_a_repo_say_the_same_why_once() {
        let (one, two) = (because("api", "Retry"), because("api", "Retry"));
        let web = because("web", "Show it");
        assert_eq!(
            of_all(&[&one, &two, &web], None),
            [
                why(Some("api"), "Retry", WhyFrom::Writer),
                why(Some("web"), "Show it", WhyFrom::Writer),
            ]
        );
    }

    #[test]
    fn with_no_why_in_the_file_the_prompt_gives_its_first_characters() {
        let api = change("api", &["a.rs"]);
        let whys = of_all(&[&api], Some(&"é".repeat(400)));
        assert_eq!(whys, [why(None, &"é".repeat(MAX_PROMPT), WhyFrom::Prompt)]);
        assert!(of_all(&[&api], Some(" \n")).is_empty());
        assert!(of_all(&[&api], None).is_empty());
    }

    #[test]
    fn an_empty_why_in_the_file_is_no_why() {
        let api = because("api", "' '");
        assert_eq!(
            of_all(&[&api], Some("Prompt")),
            [why(None, "Prompt", WhyFrom::Prompt)]
        );
    }
}
