use std::path::PathBuf;

use tako_protocol::storage::RepoId;

use crate::worktrees::live::Target;

pub fn in_merge_order(
    mut targets: Vec<Target>,
    you_set: &[PathBuf],
    of_the_check: &[PathBuf],
    of_the_story: &[RepoId],
) -> Vec<Target> {
    targets.sort_by_key(|target| {
        (
            place(you_set, &target.worktree),
            place(of_the_check, &target.worktree),
            place(of_the_story, &target.repo),
        )
    });
    targets
}

fn place<T: PartialEq>(order: &[T], one: &T) -> usize {
    order
        .iter()
        .position(|other| other == one)
        .unwrap_or(order.len())
}

#[cfg(test)]
mod tests {
    use tako_protocol::types::SessionId;

    use super::*;

    fn target(repo: &str) -> Target {
        Target {
            worktree: format!("/w/{repo}").into(),
            session: SessionId("retry".to_string()),
            repo: RepoId(repo.to_string()),
            arms: Vec::new(),
            branch: "tako/retry".to_string(),
            base: String::new(),
            base_branch: None,
            merged: None,
            pull_request: None,
            since: None,
            redo: None,
        }
    }

    fn ordered(you_set: &[&str], of_the_check: &[&str], of_the_story: &[&str]) -> Vec<String> {
        let targets = ["web", "api", "sync"].map(target).to_vec();
        let you_set: Vec<PathBuf> = you_set.iter().map(PathBuf::from).collect();
        let of_the_check: Vec<PathBuf> = of_the_check.iter().map(PathBuf::from).collect();
        let of_the_story: Vec<RepoId> = of_the_story
            .iter()
            .map(|repo| RepoId(repo.to_string()))
            .collect();
        in_merge_order(targets, &you_set, &of_the_check, &of_the_story)
            .into_iter()
            .map(|target| target.repo.0)
            .collect()
    }

    #[test]
    fn starts_as_the_storys_repo_order() {
        assert_eq!(
            ordered(&[], &[], &["sync", "api", "web"]),
            ["sync", "api", "web"]
        );
        assert_eq!(ordered(&[], &[], &["sync"]), ["sync", "web", "api"]);
    }

    #[test]
    fn the_checks_order_comes_before_the_storys() {
        assert_eq!(
            ordered(&[], &["/w/api", "/w/sync"], &["sync", "web", "api"]),
            ["api", "sync", "web"]
        );
    }

    #[test]
    fn your_order_wins_and_a_new_worktree_goes_last() {
        assert_eq!(
            ordered(&["/w/api", "/w/web"], &["/w/web"], &["sync", "web", "api"]),
            ["api", "web", "sync"]
        );
    }
}
