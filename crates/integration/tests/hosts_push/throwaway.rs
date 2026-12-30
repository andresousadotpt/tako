use std::time::{SystemTime, UNIX_EPOCH};

use super::host::RealHost;

const NAME_STARTS_WITH: &str = "tako-test-";

pub struct Throwaway<'a> {
    pub host: &'a dyn RealHost,
    name: String,
    repos: Vec<String>,
}

impl<'a> Throwaway<'a> {
    pub fn on(host: &'a dyn RealHost) -> Throwaway<'a> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        Throwaway {
            host,
            name: format!("{NAME_STARTS_WITH}{}", now.as_millis()),
            repos: Vec::new(),
        }
    }

    pub fn create(&mut self) -> String {
        println!("creating {} on {}", self.name, self.host.name());
        let repo = self.host.create(&self.name);
        self.keep(&repo);
        repo
    }

    pub fn fork(&mut self, repo: &str) -> String {
        let fork = self.host.fork(repo, &format!("{}-fork", self.name));
        self.keep(&fork);
        fork
    }

    fn keep(&mut self, repo: &str) {
        assert!(self.is_from_this_test(repo), "{repo} has another name");
        println!("created {}", self.host.page(repo));
        self.repos.push(repo.to_string());
    }

    fn close_what_is_open_in(&self, repo: &str) -> Result<(), String> {
        for number in self.host.all_open(repo)? {
            self.host.close(repo, number)?;
        }
        Ok(())
    }

    fn is_from_this_test(&self, repo: &str) -> bool {
        let name = repo.rsplit('/').next().unwrap_or_default();
        name.starts_with(&self.name)
    }
}

impl Drop for Throwaway<'_> {
    fn drop(&mut self) {
        for repo in &self.repos {
            if let Err(error) = self.close_what_is_open_in(repo) {
                println!("CLOSE BY HAND: {}: {error}", self.host.page(repo));
            }
        }
        for repo in self.repos.iter().rev() {
            let page = self.host.page(repo);
            match self.host.remove(repo) {
                Ok(what_is_left) => println!("{page} is {what_is_left}"),
                Err(error) => println!("DELETE BY HAND: {page}: {error}"),
            }
        }
    }
}
