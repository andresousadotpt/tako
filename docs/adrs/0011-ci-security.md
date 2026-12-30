# 0011 CI security: no secrets near untrusted code

**Status:** Accepted · 2026-12-18

## Context

The tako repo is public. Anyone can open a pull request, and GitHub Actions runs CI on it.

Two pipelines are planned:

- **PR checks.** `make check`: Markdown, `cargo fmt`, `cargo clippy`, `cargo test`, and `cargo deny`. Then `make check-speed` for the [speed budget](README.md#speed-budget).
- **The release job** from [0008](0008-release.md). It holds five secrets that can ship code as tako:

| Secret                              | What someone could do with it                  |
| ----------------------------------- | ---------------------------------------------- |
| Developer ID certificate            | Sign any app as us                             |
| Password of the `.p12` file         | Unlock that certificate                        |
| App Store Connect API key           | Notarize that app, so Gatekeeper trusts it     |
| Sparkle private key                 | Push an update to every installed copy of tako |
| Private key of the tap's GitHub App | Point the cask at a different `.dmg`           |

How attacks on GitHub Actions work today:

- **Pwn requests.** A workflow runs a fork's code with secrets or a token that can write. GitHub set December 2, 2026 as the day it starts to block `pull_request_target` by default in public repos. tako never uses it (rule 8), so the date doesn't matter here. Also, `actions/checkout` v7 refuses fork code in it. `issue_comment`, `workflow_run`, and checkouts done with `git` or `gh` are still open.
- **Script injection.** A PR title or branch name goes straight into a `run:` step.
- **Moved tags.** In March 2025 attackers moved the tags of `tj-actions/changed-files` to code that leaked secrets. Workflows pinned to a commit were safe.
- **Impostor commits.** A fork's commit can load under the original action's name. A commit pin alone doesn't catch it. It hit Trivy in March 2026 and `actions-cool/issues-helper` in May 2026.
- **Docker actions** can build their image at run time and pull new code, even when pinned.

## Decision

Untrusted code never runs where a secret or a write token is. Every action is locked to a commit that lives in its own repo.

### GitHub repo settings

1. Default `GITHUB_TOKEN` is read-only. Actions can't create or approve pull requests.
2. PRs from all outside contributors wait for approval before their workflows run.
3. Only GitHub's own actions are allowed. Any other action must go on the allowed list first. SHA pinning is required. The lockfile counts as a pin, so workflows can use tags like `@v7.0.1`.
4. Immutable releases are on. Nobody can swap a `.dmg` after it ships.
5. Rulesets protect `main` and `v*` tags. Only the owner can push to `main` or create a `v*` tag.
6. CODEOWNERS names the owner for the files that need their review: CI and `.github/`, dependencies and the build, ADRs and mockups, agent instructions, and the code for permissions, secrets, trust, downloads, personal data, git, and deleting data.

### Workflows

7. PR checks run on `pull_request` only, with `permissions: contents: read` and no secrets. They run only when a PR has the `run-ci` label. See [Run CI only when you ask](#run-ci-only-when-you-ask). The same checks also run on `main` after a push, and the slow ones run there every night. See [Changes](#changes). One job, `changes`, can also read the list of runs (`actions: read`).
8. No workflow uses `pull_request_target`, `issue_comment`, or `workflow_run` to run PR code.
9. Every action that a workflow uses is in `.github/workflows/actions.lock`, made with `gh actions-lock`. Dependabot updates it. The `require lockfile` Actions policy blocks any workflow that isn't in it.
10. Event data reaches scripts through `env:`, never as `${{ github.event.* }}` inside `run:`.
11. zizmor checks every workflow in CI, with its online audits on, so `impostor-commit` runs.
12. No Docker actions that build their image at run time. Use JavaScript or composite actions, or an image pinned by digest.
13. GitHub-hosted runners only.
14. CI runs `cargo deny check` on `main`, and on every PR with `run-ci`: known vulnerabilities, licenses, and crate sources. Every build uses `cargo build --locked`.

### Run CI only when you ask

A PR's checks wait until it has the `run-ci` label. The team tests its own PRs on a Mac and doesn't need it. On every other PR, a maintainer adds it. Most PRs need many pushes before they're ready, and each push would start a run.

```yaml
on:
    pull_request:
        types: [opened, synchronize, reopened, labeled]

jobs:
    check:
        if: contains(github.event.pull_request.labels.*.name, 'run-ci')
```

- **Add the label:** the checks run. Each later push runs them again.
- **Remove the label:** later pushes skip the checks.
- **No label:** the checks show as skipped. A skipped job takes no runner.
- **`gate` sums them up.** It runs every time. It fails without the label, and when a check failed, was canceled, or was skipped by mistake.
- **Only people with triage access or more can add a label,** so a stranger can't start CI. Rule 2 still applies to outside contributors.
- **Minutes cost nothing either way.** GitHub doesn't bill Actions minutes in public repos. The label saves runner time and keeps the PR's checks list short.

### Release job

The release runs as two jobs. `cargo build` runs the `build.rs` scripts and proc macros of every crate, so the build never sees a secret.

| Job   | Secrets  | What it does                                                               |
| ----- | -------- | -------------------------------------------------------------------------- |
| Build | None     | Builds the three programs and uploads them as an artifact                  |
| Sign  | All five | Downloads the artifact, signs, notarizes, builds the `.dmg`, and publishes |

15. All five secrets live in a `release` environment. Only `v*` tags can use it, and each run waits for the owner's approval. Only the sign job uses it.
16. The sign job restores no caches, so a poisoned cache can't reach the secrets.
17. The sign job uses as few third-party actions as it can. It signs, notarizes, and builds the `.dmg` with Apple's own tools in `run:` steps.
18. Notarization uses a team App Store Connect API key, not an Apple ID password.
19. The tap push uses a GitHub App token that can only write to `homebrew-tap`, not a personal access token.
20. The sign job adds an artifact attestation for each `.dmg`.
21. The sign job signs the update and the appcast with the Sparkle key. It pipes the key from the secret into `sign_update --ed-key-file -` and `generate_appcast --ed-key-file -`. The key never goes on the command line or into a file on the runner, and the job never imports it into a Keychain.

## Options

| Option                                      | Verdict                                                                                                                          |
| ------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------- |
| **Locked actions, secrets behind approval** | **Chosen.** A fork never reaches a secret, and every release needs the owner                                                     |
| Sign the appcast on the owner's Mac         | Safer for the Sparkle key, which never leaves the Mac. But every release needs a manual step, and the Mac becomes the weak point |
| Commit pins without a lockfile              | No: misses actions that other actions use, and impostor commits                                                                  |
| Self-hosted macOS runner                    | No: GitHub says they should almost never be used for public repos. Fork code could stay on the machine                           |
| Build and sign in one job                   | No: any crate's build script could read the signing secrets                                                                      |
| Run PR checks on every push                 | No: most pushes are work in progress. `run-ci` goes on when a PR is ready to check                                               |
| Approve each run through an environment     | No: one click per push. A label is one click per PR                                                                              |
| Do nothing until the first release          | No: the first workflow sets the pattern for the rest                                                                             |

## Consequences

- **Good:** a stranger's PR can't reach a secret or push code.
- **Good:** users can check that a `.dmg` came from our release job.
- **Cost:** each release waits for the owner to approve it.
- **Cost:** each new action needs a review, a lockfile entry, and a place on the allowed list.
- **Cost:** the artifact moves between two jobs, so the sign job must check that it came from the build job of the same run.
- **Risk:** someone takes over the owner's GitHub account. They could approve a release. Fallback: a passkey or hardware key on the account, and rotate all five secrets `[AI INFERRED]`.
- **Risk:** a bad action inside the sign job reads the secrets. That's why step 17 keeps actions out of it.

## Changes

- **2026-12-22:** @andresousadotpt decided that the checks also run on each push to `main`. Work lands there without a PR, so CI never saw it. The run has no secrets and a read-only token, as on a PR, and only the owner can push to `main` (rule 5). PRs still need the `run-ci` label.
- **2026-12-23:** @andresousadotpt decided to ban code comments, and to check it with a linter. A strictly necessary comment needs approval first. So `make check` also runs `make check-comments` ([AGENTS.md](../../AGENTS.md#code-comments)).
- **2026-12-25:** @andresousadotpt decided that a change to only docs or designs skips the two Mac jobs. Each push of docs held them for about 40 minutes. The other jobs still run ([TDD 0004](../tdds/0004-tests.md#ci)).
- **2026-12-27:** @andresousadotpt decided to publish the docs on GitHub Pages from a workflow ([0023](0023-docs-site.md)). It runs only on `main`. The build job has a read-only token. Only the deploy job can write to Pages, and it runs no code from npm.
- **2026-12-29:** @andresousadotpt decided that the team adds `run-ci` to its own PRs when they're ready, without asking each time. This doesn't cover PRs from outside contributors, and it doesn't cover merging.
- **2026-12-29:** @andresousadotpt decided that automated UI and end-to-end tests are part of the testing flow. So CI has two more Mac jobs, for the language server tests and the previews (#245). CI now downloads rust-analyzer, Rust's library source, and TypeScript 7 at pinned versions, and uploads the preview pictures. Both jobs have `cache-mode: read`, so they can restore a cache but never save one ([TDD 0004](../tdds/0004-tests.md#ci)).
- **2026-12-29:** @andresousadotpt decided to prepare branch rules for `main`. Ahead of them, CODEOWNERS names the owner for more files, and the checks get a `gate` job. The rules aren't on yet.
- **2026-12-29:** @andresousadotpt decided that the team tests on a Mac, merges to `main`, and doesn't wait for CI. A full run needed four Macs for about 106 minutes in total, and the repo gets five Macs at once. So the last green run took 130 minutes, most of them in the queue. Now:
    - **After a merge,** one Mac job checks `main` again. A newer push takes the place of a run that waits. So some commits get no run of their own.
    - **Every night,** `nightly.yml` runs the speed, language server, and preview jobs on `main`. They no longer run on PRs.
    - **A PR from outside the team** still waits for `run-ci` and its checks. Its code never runs on the team's Macs.

## Sources

- Secure use of GitHub Actions: https://docs.github.com/en/actions/reference/security/secure-use
- `pull_request_target` blocked by default (Nov 2, 2026): https://github.blog/changelog/2026-11-02-pull_request_target-blocked-by-default-december-2/
- Safer `actions/checkout` defaults (June 18, 2026): https://github.blog/changelog/2026-06-18-safer-pull_request_target-defaults-for-github-actions-checkout
- Read-only cache for untrusted triggers (June 26, 2026): https://github.blog/changelog/2026-06-26-read-only-actions-cache-for-untrusted-triggers/
- `cache-mode`, enforced through the cache token: https://docs.github.com/en/actions/reference/workflows-and-actions/dependency-caching#controlling-cache-access-with-cache-mode
- Action policy with SHA pinning (Aug 15, 2025): https://github.blog/changelog/2025-08-15-github-actions-policy-now-supports-blocking-and-sha-pinning-actions/
- Actions workflow lockfiles GA (Oct 28, 2026): https://github.blog/changelog/2026-10-28-github-actions-workflow-lockfiles-are-generally-available/
- A lockfile satisfies SHA pinning: https://docs.github.com/en/actions/concepts/security/workflow-dependency-lockfiles
- Require lockfile policy: https://docs.github.com/en/actions/how-tos/administer/control-workflow-execution
- cargo-deny: https://embarkstudios.github.io/cargo-deny/
- `cargo build --locked`: https://doc.rust-lang.org/cargo/commands/cargo-build.html
- Approve runs from forks: https://docs.github.com/en/actions/how-tos/manage-workflow-runs/approve-runs-from-forks
- Events that trigger workflows, `pull_request` activity types: https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows
- No billable minutes in public repos: https://docs.github.com/en/billing/concepts/product-billing/github-actions
- Immutable releases GA (Oct 28, 2025): https://github.blog/changelog/2025-10-28-immutable-releases-are-now-generally-available/
- Artifact attestations: https://docs.github.com/en/actions/how-tos/secure-your-work/use-artifact-attestations/use-artifact-attestations
- zizmor audits: https://docs.zizmor.sh/audits/
- tj-actions compromise, CVE-2025-30066: https://www.cisa.gov/news-events/alerts/2025/03/18/supply-chain-compromise-third-party-github-action-cve-2025-30066
- What still works against Actions, Tier 3 (Wiz, Oct 2026): https://www.wiz.io/blog/github-actions-security-pwn-request-reckoning
- Impostor commits, Tier 3, sponsored (Nov 24, 2026): https://thehackernews.com/2026/11/hackers-found-way-around-github-sha.html
- Sparkle setup and keys: https://sparkle-project.org/documentation/
- `sign_update` options, `--ed-key-file -` reads the key from standard input (Sparkle 2.x branch, read 2026-12-18): https://github.com/sparkle-project/Sparkle/blob/2.x/sign_update/main.swift
- `generate_appcast` options, same flag (Sparkle 2.x branch, read 2026-12-18): https://github.com/sparkle-project/Sparkle/blob/2.x/generate_appcast/main.swift
