use super::HostRepo;
use crate::plain_output::plain;

const ERROR_MARK: &str = "##[error]";
const BYTE_ORDER_MARK: char = '\u{feff}';

pub fn number_in<'a>(url: &'a str, repo: &HostRepo, marks: &[&str]) -> Option<&'a str> {
    let (host, path) = url.strip_prefix("https://")?.split_once('/')?;
    let inside = path.get(repo.path.len()..)?.strip_prefix('/')?;
    let is_in_the_repo = host.eq_ignore_ascii_case(&repo.host)
        && path[..repo.path.len()].eq_ignore_ascii_case(&repo.path);
    if !is_in_the_repo {
        return None;
    }
    let place = inside.split(['?', '#']).next()?;
    let (before, number) = place.rsplit_once('/')?;
    let parts: Vec<&str> = before.split('/').collect();
    let fits = parts.len() == marks.len()
        && parts
            .iter()
            .zip(marks)
            .all(|(part, mark)| part == mark || (mark.is_empty() && is_a_number(part)));
    (fits && is_a_number(number)).then_some(number)
}

fn is_a_number(part: &str) -> bool {
    !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit())
}

pub fn of_github_actions(printed: &str) -> String {
    let lines: Vec<&str> = printed.lines().map(words_of_a_github_line).collect();
    let last_error = lines.iter().rposition(|line| line.starts_with(ERROR_MARK));
    let end = last_error.map_or(lines.len(), |place| place + 1);
    plain(&lines[..end].join("\n"))
}

fn words_of_a_github_line(line: &str) -> &str {
    let after_the_step = line.splitn(3, '\t').nth(2).unwrap_or(line);
    let text = after_the_step.trim_start_matches(BYTE_ORDER_MARK);
    match text.split_once(' ') {
        Some((time, words)) if is_a_time(time) => words,
        None if is_a_time(text) => "",
        _ => text,
    }
}

fn is_a_time(text: &str) -> bool {
    text.ends_with('Z') && text.contains('T') && text.starts_with(|first: char| first.is_numeric())
}

#[cfg(test)]
mod tests {
    use super::*;

    const GITHUB: [&str; 4] = ["actions", "runs", "", "job"];

    fn repo() -> HostRepo {
        HostRepo::new("github.com", "acme/api").unwrap()
    }

    #[test]
    fn a_job_has_its_number_in_its_link() {
        for url in [
            "https://github.com/acme/api/actions/runs/7/job/21",
            "https://GitHub.com/Acme/api/actions/runs/7/job/21?pr=12",
            "https://github.com/acme/api/actions/runs/7/job/21#step:4:1",
        ] {
            assert_eq!(number_in(url, &repo(), &GITHUB), Some("21"), "{url}");
        }
    }

    #[test]
    fn a_link_to_anything_else_has_no_job() {
        for url in [
            "https://github.com/acme/web/actions/runs/7/job/21",
            "https://github.com/acme/api-2/actions/runs/7/job/21",
            "https://example.com/acme/api/actions/runs/7/job/21",
            "https://github.com/acme/api/actions/runs/7",
            "https://github.com/acme/api/actions/runs/x/job/21",
            "https://github.com/acme/api/actions/runs/7/job/--web",
            "https://ci.example.com/build/21",
            "https://github.com/a\u{e9}",
            "lint",
        ] {
            assert_eq!(number_in(url, &repo(), &GITHUB), None, "{url}");
        }
    }

    #[test]
    fn a_github_log_ends_at_its_last_error_and_has_no_times_or_colors() {
        let log = "lint\tUNKNOWN STEP\t\u{feff}2026-12-20T10:00:00.1234567Z cargo clippy\nlint\tRun clippy\t2026-12-20T10:00:01.1234567Z \u{1b}[31munused\u{1b}[0m variable\nlint\tRun clippy\t2026-12-20T10:00:01.1234567Z\nlint\tRun clippy\t2026-12-20T10:00:02.1234567Z ##[error]Process completed with exit code 101.\nlint\tPost\t2026-12-20T10:00:03.1234567Z Cleaning up\n";
        assert_eq!(
            of_github_actions(log),
            "cargo clippy\nunused variable\n\n##[error]Process completed with exit code 101."
        );
        assert_eq!(of_github_actions("no error here\n"), "no error here");
    }
}
