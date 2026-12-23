# 0009 Git hosts: GitHub and GitLab

**Status:** Accepted · 2026-12-18

## Context

tako works with any git repo. Plain git work (worktrees, branches, commits, push) uses the `git` CLI, so it works the same everywhere. See [0004](0004-code-views.md).

Some features need the git host, the service where the repo's remote lives:

- [pull requests](../product/workspace.md#pull-requests), including one linked PR per repo for a [task across repos](../product/sessions.md#a-task-across-repos),
- review comments and CI status, for heartbeats and the [debug loop](../loops/debug.md),
- issues, for the [explore loop](../loops/explore.md) and for turning an issue into a task.

`takod` runs under launchd ([0002](0002-process-model.md)), whose `PATH` has no Homebrew folder. Nobody is there to answer a CLI prompt.

tako must not favor one host. It supports GitHub and GitLab first.

## Decision

Put every host feature behind one small git host layer, with one driver per host. Each driver uses that host's official CLI.

| Host   | Driver | Covers                             |
| ------ | ------ | ---------------------------------- |
| GitHub | `gh`   | github.com and GitHub Enterprise   |
| GitLab | `glab` | gitlab.com and self-managed GitLab |

- **One name in tako.** tako always says "pull request". On GitLab the UI adds "(merge request)" once, so GitLab users know what it means.
- **Host from the remote.** tako reads the repo's git remote. `github.com` and `gitlab.com` are known. For a self-hosted server, you tell tako once which host type it runs.
- **SSH host aliases.** A remote like `git@github-work:org/repo` uses an alias from your SSH config. tako finds the real host with `ssh -G github-work`.
- **Base remote.** PRs target `upstream` if it exists, else `origin`. You can change it per repo on the Repos page.
- **Logins stay in the CLIs.** `gh auth login` and `glab auth login` hold the tokens. tako doesn't store them. On first use, tako warns if the CLI keeps its token in a plain text file instead of the Keychain.
- **Arms don't use your login.** Only `takod` pushes and opens PRs. See [0014](0014-trust-sandbox.md#only-takod-pushes).
- **Mixed hosts work.** A session can have one repo on GitHub and one on GitLab. Each PR links to the others by URL, with the merge order.
- **Repos with no known host** still get everything else. tako hides PR and issue features for them.

What the layer does:

| Action               | GitHub                                                                                                                 | GitLab                                                             |
| -------------------- | ---------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------ |
| Open a PR            | `gh pr create`                                                                                                         | `glab mr create`                                                   |
| Read review comments | `gh pr view --json comments,reviews`, plus `gh api repos/{owner}/{repo}/pulls/{n}/comments` for comments on diff lines | `glab mr view -F json`, plus `glab api` for comments on diff lines |
| CI status            | `gh pr checks --json`                                                                                                  | `glab mr view -F json` (the pipeline of the pull request)          |
| List and read issues | `gh issue list`, `gh issue view`                                                                                       | `glab issue list`, `glab issue view`                               |

When a CLI has no command for something, the driver calls the host's API through the same CLI (`gh api`, `glab api`), so it still uses your login.

How the drivers run the CLIs:

- **No prompts.** With `GH_PROMPT_DISABLED=1` for `gh`, and `--json` output wherever a command has it.
- **Absolute paths.** `takod` finds `gh`, `glab`, and `git` once when it starts, and runs them by full path.

### Watching a PR

Heartbeats and bots that wait on a PR poll it:

- **Every 60 seconds per watched PR**, with ETags. GitHub doesn't count a `304 Not Modified` reply against your rate limit.
- **Webhooks only with your own tunnel.** The webhook server listens on `127.0.0.1` ([0002](0002-process-model.md)). If you run a tunnel, a PR comment can start a bot at once instead of within a minute.

"Who knows this area best" in the [explore loop](../loops/explore.md) comes from the local `git log`, not the host API.

## Options

| Option                             | Verdict                                                               |
| ---------------------------------- | --------------------------------------------------------------------- |
| **Official CLIs behind one layer** | **Chosen.** Reuses your login, follows the rule to use existing tools |
| API crates (`octocrab`, `gitlab`)  | No: tako would have to store tokens and run its own login flow        |
| GitHub only, GitLab later          | No: tako would be built around GitHub and hard to change later        |
| Bitbucket, Gitea, Forgejo now      | Later. The layer makes each one a new driver, not a rewrite           |

## Consequences

- **Good:** adding a host is one driver. Nothing else in tako changes.
- **Cost:** you need `gh` or `glab` installed and signed in. tako checks on first use and tells you how.
- **Cost:** two CLIs to test against on every release. For now, only `gh` is tested for real. @andresousadotpt decided on 2026-12-21 to build GitLab without that test.
- **Cost:** polling uses your rate limit. GitHub gives 5,000 REST requests an hour per user, shared with every other tool that uses your login.
- **Limit:** a PR comment starts a bot within a minute, not at once, unless you run a tunnel.

## Sources

- GitHub CLI manual: https://cli.github.com/manual/
- GitLab CLI: https://gitlab.com/gitlab-org/cli
- GitLab merge requests: https://docs.gitlab.com/user/project/merge_requests/
- GitHub REST rate limits and conditional requests: https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api
- Review comments on diff lines: https://docs.github.com/en/rest/pulls/comments
- `gh` environment variables, `GH_PROMPT_DISABLED`: https://cli.github.com/manual/gh_help_environment
- `ssh -G`: https://man.openbsd.org/ssh#G
