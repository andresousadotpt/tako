# Security

tako is in development and has no release yet. Don't rely on it to keep anything safe. Until the first release, report a security problem in a public issue, however serious it is.

## How to report

1. Open [the Bug form](https://github.com/andresousadotpt/tako/issues/new?template=bug.yml).
2. Say what you found, how to reproduce it, and what an attacker could do with it.
3. Leave out real secrets, like tokens and keys, and personal data. Anyone can read the issue.

## After the first release

Then you report a security problem in private, never in a public issue:

1. Open the repo's **Security** tab.
2. Click **Report a vulnerability**. Or go straight to [the form](https://github.com/andresousadotpt/tako/security/advisories/new).

Only you and the maintainers see the report. We confirm it, fix it, and publish an advisory that credits you, unless you'd rather not be named.

## In scope

| Part             | For example                                                                                                                                                                                               |
| ---------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `takod`          | Its socket, the Keychain, or redaction that lets a secret through. See [ADR 0006](docs/adrs/0006-system.md)                                                                                               |
| Sandbox          | A bot that writes outside its worktree, a bot or language server that reads your keys, or the test of a coding exercise that reaches the network. See [ADR 0014](docs/adrs/0014-trust-sandbox.md#sandbox) |
| Repo trust       | Repo config that runs before you trust the repo, or fills in a Keychain value. See [ADR 0014](docs/adrs/0014-trust-sandbox.md#repo-trust)                                                                 |
| Release pipeline | A workflow, signing secret, update, or Homebrew cask that someone could use to ship code as tako. See [ADR 0011](docs/adrs/0011-ci-security.md)                                                           |

## Out of scope

- Bugs in the agents tako runs, like Claude Code or Codex. Report those to their makers.
- Attacks that need control of your Mac or your user account first.

## Versions that get fixes

Until the first release, fixes go only to `main`. After it, only the latest release gets fixes. tako updates itself, so the fix reaches you in the next update.
