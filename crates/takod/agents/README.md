# Shipped agent profiles

The [agent profiles](../../../docs/adrs/0003-agents.md#agent-profiles) that tako ships, with the lockfile for each npm adapter. `takod` builds them in, so they're read only. A profile in `~/.tako/agents/` with the same `name` wins.

| File                                           | What it is                                                         |
| ---------------------------------------------- | ------------------------------------------------------------------ |
| [claude-code.yaml](claude-code.yaml)           | Claude Code, through `claude-agent-acp` 0.118.1                    |
| [claude-code.lock.json](claude-code.lock.json) | The `package-lock.json` that pins every `claude-agent-acp` package |
| [codex.yaml](codex.yaml)                       | Codex, through `codex-acp` 2.16.1                                  |
| [codex.lock.json](codex.lock.json)             | The `package-lock.json` that pins every `codex-acp` package        |
| [opencode.yaml](opencode.yaml)                 | OpenCode, which speaks ACP itself. No adapter                      |
| [gemini.yaml](gemini.yaml)                     | Gemini CLI, which speaks ACP itself                                |
| [antigravity.yaml](antigravity.yaml)           | Antigravity CLI, which speaks ACP itself                           |
| [github-copilot.yaml](github-copilot.yaml)     | GitHub Copilot CLI, which speaks ACP itself                        |

[ADR 0019](../../../docs/adrs/0019-shipped-agents.md) holds the values for every shipped agent. Each new one needs a row in `SHIPPED`, in `src/agents/shipped.rs`. The order there is the order in the app.

## Update an adapter

1. Download the new tarball and take its SHA-256:

    ```sh
    curl -fsSLO https://registry.npmjs.org/@agentclientprotocol/codex-acp/-/codex-acp-2.16.1.tgz
    shasum -a 256 codex-acp-2.16.1.tgz
    ```

2. Make the lockfile in an empty folder. `takod` writes the same `package.json` before `npm ci`, so the lockfile matches it:

    ```sh
    echo '{"name":"tako-adapter","private":true,"dependencies":{"@agentclientprotocol/codex-acp":"2.16.1"}}' > package.json
    npm install --package-lock-only --ignore-scripts --no-audit --no-fund
    ```

3. Copy `package-lock.json` over the lockfile here, and set `version` and `sha256` in the profile.
4. Check that `agent_version` in the profile still points at the agent's own version.
5. Set `own_program.oldest_version` to the oldest agent the new adapter runs with, and `megabytes` to what each install puts on the disk.
6. Update the version in ADR 0019 and ADR 0003.
