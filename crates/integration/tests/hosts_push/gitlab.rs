use serde_json::Value;
use tako_protocol::git_host::HostType;

use super::host::{RealHost, numbers, wait_until};

pub struct Gitlab;

impl Gitlab {
    fn field(&self, args: &[&str], name: &str) -> String {
        let printed: Value = serde_json::from_str(&self.run(args)).unwrap();
        printed[name].as_str().unwrap().to_string()
    }

    fn post(&self, path: &str, new_name: &str) -> String {
        let args = [
            "api",
            "--hostname",
            self.name(),
            "--method",
            "POST",
            path,
            "-f",
            &format!("path={new_name}"),
            "-f",
            &format!("name={new_name}"),
            "-f",
            "visibility=private",
        ];
        self.field(&args, "path_with_namespace")
    }
}

fn api_path(repo: &str) -> String {
    format!("projects/{}", repo.replace('/', "%2F"))
}

impl RealHost for Gitlab {
    fn host_type(&self) -> HostType {
        HostType::Gitlab
    }

    fn name(&self) -> &'static str {
        "gitlab.com"
    }

    fn create(&self, name: &str) -> String {
        self.post("projects", name)
    }

    fn fork(&self, repo: &str, name: &str) -> String {
        self.post(&format!("{}/fork", api_path(repo)), name)
    }

    fn all_open(&self, repo: &str) -> Result<Vec<u64>, String> {
        let page = self.page(repo);
        let list = ["mr", "list", "--repo", &page, "--output", "json"];
        numbers(&self.try_run(&list)?, "iid")
    }

    fn merge(&self, repo: &str, number: u64, commit: &str) {
        let path = format!("{}/merge_requests/{number}", api_path(repo));
        let state = ["api", "--hostname", self.name(), &path];
        wait_until("GitLab can merge it", || {
            self.field(&state, "detailed_merge_status") == "mergeable"
        });
        self.run(&[
            "mr",
            "merge",
            &number.to_string(),
            "--repo",
            &self.page(repo),
            "--auto-merge=false",
            "--sha",
            commit,
            "--yes",
        ]);
    }

    fn close(&self, repo: &str, number: u64) -> Result<(), String> {
        let page = self.page(repo);
        self.try_run(&["mr", "close", &number.to_string(), "--repo", &page])
            .map(drop)
    }

    fn remove(&self, repo: &str) -> Result<String, String> {
        let path = api_path(repo);
        self.try_run(&[
            "api",
            "--hostname",
            self.name(),
            "--method",
            "DELETE",
            &path,
        ])?;
        Ok("deleted. GitLab keeps it for 30 days".to_string())
    }
}
