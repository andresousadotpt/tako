use tako_protocol::git_host::HostType;

use super::host::{RealHost, numbers, wait_until};

const DELETES_REPOS: &str = "delete_repo";

#[derive(Default)]
pub struct Github {
    organization: Option<String>,
}

impl Github {
    pub fn in_an_organization(name: String) -> Github {
        let path = format!("orgs/{name}");
        let github = Github {
            organization: Some(name),
        };
        let setting = ".members_can_fork_private_repositories";
        let allows_forks = github.run(&["api", &path, "--jq", setting]);
        assert_eq!(
            allows_forks, "true",
            "turn on \"Allow forking of private repositories\" in the organization's settings"
        );
        github
    }

    fn owner(&self) -> String {
        let you = || self.run(&["api", "user", "--jq", ".login"]);
        self.organization.clone().unwrap_or_else(you)
    }

    fn may_delete_repos(&self) -> Result<bool, String> {
        let args = [
            "auth",
            "status",
            "--active",
            "--hostname",
            self.name(),
            "--json",
            "hosts",
            "--jq",
            ".hosts[][].scopes",
        ];
        let scopes = self.try_run(&args)?;
        Ok(scopes.split(", ").any(|scope| scope == DELETES_REPOS))
    }
}

impl RealHost for Github {
    fn host_type(&self) -> HostType {
        HostType::Github
    }

    fn name(&self) -> &'static str {
        "github.com"
    }

    fn create(&self, name: &str) -> String {
        let repo = format!("{}/{name}", self.owner());
        self.run(&["repo", "create", &repo, "--private"]);
        repo
    }

    fn fork(&self, repo: &str, name: &str) -> String {
        let path = format!("repos/{repo}");
        let allow = "allow_forking=true";
        self.run(&["api", "--method", "PATCH", &path, "-F", allow, "--silent"]);
        let path = format!("{path}/forks");
        let name = format!("name={name}");
        self.run(&[
            "api",
            "--method",
            "POST",
            &path,
            "-f",
            &name,
            "--jq",
            ".full_name",
        ])
    }

    fn all_open(&self, repo: &str) -> Result<Vec<u64>, String> {
        let list = ["pr", "list", "--repo", repo, "--json", "number"];
        numbers(&self.try_run(&list)?, "number")
    }

    fn merge(&self, repo: &str, number: u64, commit: &str) {
        let number = number.to_string();
        let state = [
            "pr",
            "view",
            &number,
            "--repo",
            repo,
            "--json",
            "mergeable",
            "--jq",
            ".mergeable",
        ];
        wait_until("GitHub can merge it", || self.run(&state) == "MERGEABLE");
        self.run(&[
            "pr",
            "merge",
            &number,
            "--repo",
            repo,
            "--merge",
            "--match-head-commit",
            commit,
        ]);
    }

    fn close(&self, repo: &str, number: u64) -> Result<(), String> {
        self.try_run(&["pr", "close", &number.to_string(), "--repo", repo])
            .map(drop)
    }

    fn remove(&self, repo: &str) -> Result<String, String> {
        if self.may_delete_repos()? {
            self.try_run(&["repo", "delete", repo, "--yes"])?;
            return Ok("deleted".to_string());
        }
        self.try_run(&["repo", "archive", repo, "--yes"])?;
        Ok("archived, because your gh sign-in may not delete repos".to_string())
    }
}
