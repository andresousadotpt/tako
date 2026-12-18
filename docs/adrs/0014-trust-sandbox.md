# 0014 Repo trust and bot sandbox

**Status:** Accepted · 2026-12-18

## Context

tako runs agents on your Mac. They can reach your repos, your git host login, and your secrets. Three things can turn that against you:

- **Repo config runs code.** A repo's `.agents/mcp.json` lists stdio commands ([0012](0012-mcp-servers.md)). `.tako/` holds bots, arms, and permission rules ([Sessions](../product/sessions.md#global-or-repo)). Today `takod` sends a repo's servers to every agent when a session opens. So opening a cloned repo runs its commands. A repo file can also put `${keychain:…}` in the headers of a server it controls, and tako fills in your secret.
- **Arms can use your git host login.** Any arm that runs shell commands can run `gh auth token` or `git push --force`. `gh auth login` asks for the `repo` scope by default, which covers all your private repos `[AI INFERRED]`.
- **Text from strangers reaches arms.** Issue bodies, PR comments, CI logs, web pages, and email go into prompts. Bots read them while you're away.

Other tools have been hit by the first problem:

- **Cursor, CVE-2025-54136 (MCPoison).** A repo's MCP config could change after you approved it once, and the new command ran with no new prompt. Fixed in 1.3: any change needs approval again.
- **Claude Code, CVE-2025-59536 and later.** Project files ran code, or skipped the MCP consent prompt, before you accepted the trust dialog. Fixed in later versions.

What others do:

| Tool        | Repo trust                                                                  | Sandbox                                                                                  |
| ----------- | --------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------- |
| VS Code     | Workspace Trust. A new folder opens in Restricted Mode: no tasks, no agents | none                                                                                     |
| Claude Code | A trust dialog per folder                                                   | Seatbelt on macOS, bubblewrap on Linux. Writes only to the working folder. Network proxy |
| Codex       | Not checked                                                                 | Seatbelt on macOS, bubblewrap on Linux. `workspace-write` is the default                 |

What limits the choice:

- **tako's rules.** tako's code never names an agent ([0003](0003-agents.md)). Permission modes and rules come from [0013](0013-permission-modes.md). In Auto review and Full access, deny rules hold only on Claude Code.
- **Bots can't answer prompts.** A safety gate that only asks doesn't protect a bot.
- **Not every agent has a sandbox.** Sessions can use the agent's own. Bots need one that tako controls.

## Decision

tako asks before it trusts a repo's config, keeps secrets and pushes out of arms' reach, marks untrusted text, and runs every bot in an OS sandbox.

### Repo trust

1. The first time you open a repo with repo config (`.agents/mcp.json` or anything in `.tako/`), tako lists what it would run: stdio commands, bots, arms and their tools, and permission rules.
2. You pick **Trust** or **Not now**. Until you trust the repo, tako ignores its config. The code itself still works.
3. When any of those files change, tako asks again and shows the diff.

### Secrets

- **Keychain values only in global files.** `${keychain:…}` works only in files under `~/.tako`. In a repo file, tako refuses to fill it in and says why.
- **Repo bots start off.** After you trust a repo, you turn each of its bots on yourself.

### Only `takod` pushes

- **Sessions.** Push and open a PR are tako actions you approve. Arms don't push.
- **Bots.** `takod` pushes to `tako/<bot>/…` branches only, never force-pushes, and opens draft PRs.
- **Default deny rules.** tako ships these in the global rules, in the [0013](0013-permission-modes.md#rules) format:

```yaml
permissions:
    deny:
        - run(git push *)
        - run(gh *)
        - run(glab *)
        - run(security *)
        - read(~/.ssh/**)
        - read(~/.aws/**)
        - read(~/.config/gh/**)
        - read(~/.config/glab-cli/**)
```

### Untrusted text

- Issue bodies, PR comments, CI logs, web pages, and email reach arms inside a block marked untrusted.
- A bot that a heartbeat or webhook starts from such text, or that reads such text, can't use Auto review or Full access.

### Sandbox

Two layers. The agent's own sandbox covers the commands it runs. tako's sandbox covers the whole bot agent.

**1. The agent's own sandbox (sessions and bots).** tako turns it on when the session starts, over ACP or with a flag. It never writes the agent's config files.

| Agent       | Covers                        | How tako turns it on                                                            |
| ----------- | ----------------------------- | ------------------------------------------------------------------------------- |
| Claude Code | Shell commands                | `sandbox` in `_meta.claudeCode.options`, with `allowUnsandboxedCommands: false` |
| Codex       | Shell commands and file edits | The 0013 mode (`read-only` or `workspace-write`), plus `additionalDirectories`  |
| Antigravity | Shell commands                | `--mode proceed-in-sandbox`                                                     |
| Cursor      | Shell commands                | `--sandbox enabled` `[AI INFERRED]` from a forum post                           |

An agent's own sandbox leaves out the agent process, its MCP servers, and, except on Codex, its file tools. Claude Code's docs say its sandbox "isn't a security boundary".

**2. tako's sandbox (bots only).** tako starts each bot's agent with `/usr/bin/sandbox-exec`, which comes with macOS. It covers the agent process, its MCP servers, and every tool.

| What     | Rule                                                                                                       |
| -------- | ---------------------------------------------------------------------------------------------------------- |
| Writes   | The bot's worktree, its memory folder, and temp                                                            |
| No reads | `~/.ssh`, `~/.aws`, `~/.config/gh`, `~/.gnupg`, and the rest of `~/.tako`, except the bot's pinned adapter |
| Network  | All hosts, unless the bot's rules deny one with `fetch()`                                                  |
| Linux    | bubblewrap, later                                                                                          |

- **No nesting.** A sandboxed process can't start a second Seatbelt sandbox. Inside tako's sandbox, tako turns the agent's own sandbox off, and tako's profile plus your 0013 rules hold instead.
- **Fallback.** If `sandbox-exec` is missing or fails to start the agent, the bot runs with the agent's own sandbox (layer 1) and your rules. The bot shows "Agent sandbox only".
- **Agent config stays read-only.** In the agent's folders, tako denies writes to settings, hooks, rules, and agent instructions, like `~/.claude/settings.json` and `~/.codex/config.toml`. A bot can't plant a hook that runs later outside the sandbox.
- **No file or terminal hand-off.** For bots, tako doesn't offer the ACP `fs` and `terminal` capabilities. Otherwise the agent could hand file reads and commands to `takod`, which runs outside the sandbox.
- **One interface.** tako's sandbox sits behind one interface, so it can move to Endpoint Security (`es_new_descendants_client`, macOS 27 and later) if Apple removes `sandbox-exec`. We ask Apple for its entitlement only then.

#### What each agent adds

tako keeps a list per agent of what it needs inside the sandbox, and adds it to the bot's profile.

| Agent       | Also writes                                   | Login                        | Its own sandbox                                                 |
| ----------- | --------------------------------------------- | ---------------------------- | --------------------------------------------------------------- |
| Claude Code | `~/.claude`, `~/.claude.json`, `/private/tmp` | Keychain                     | Off: tako sends `sandbox: {enabled: false}`                     |
| Codex       | `~/.codex`                                    | `~/.codex/auth.json`         | Off: a Codex permission profile with no sandbox that still asks |
| Gemini CLI  | `~/.gemini`                                   | `~/.gemini/oauth_creds.json` | Off: tako sets `GEMINI_SANDBOX=false`                           |

Each agent reads its own login inside the sandbox, so a bot can read it too. tako sets `CLAUDE_CODE_SUBPROCESS_ENV_SCRUB=1` so Claude Code's shell commands don't get the token in their environment.

## Options

| Option                                      | Verdict                                                                                                                        |
| ------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------ |
| **Repo trust, plus an OS sandbox for bots** | **Chosen.** Blocks repo config that runs on open, and limits what a bot can reach. Works on every ACP agent                    |
| Only each agent's own sandbox, for bots too | No: it covers shell commands only. A bot's Read tool or MCP server could still read `~/.ssh`                                   |
| Do nothing: rely on each agent's own gates  | No: repo MCP servers come from tako, not the agent. Bots can't answer prompts. Agents without a sandbox get none               |
| A container or VM per bot                   | No: heavy on macOS, slow to start, and agents' logins and tools live on the host. Maybe later for bots that run untrusted code |
| Trust prompt only, no sandbox               | No: a trusted repo can still hold a bad dependency, and untrusted text can still steer a bot                                   |

## Consequences

- **Good:** opening a cloned repo runs nothing until you say so.
- **Good:** a bot can't read your keys or push to your main branch, even if a comment fools it.
- **Cost:** one more prompt per new repo, and again when its config changes.
- **Cost:** a sandbox profile to keep working with each adapter. One report says Node 22 crashes at start under a strict profile on macOS 26.6.
- **Cost:** [Workspace › Gates](../product/workspace.md#gates) changes: tako now adds safety gates of its own.
- **Risk:** the Keychain stays reachable inside the sandbox, because agents keep their own login there. `run(security *)` and `run(gh *)` close the common paths, not every one. See [Open](#open).
- **Risk:** `sandbox-exec` is deprecated, and Apple doesn't support it for other apps. No removal is announced. Codex, Claude Code, Bazel, and Gemini CLI still use it. Fallback: the agent's own sandbox, then Endpoint Security.
- **Risk:** deny rules don't hold in Auto review and Full access on most agents ([0013](0013-permission-modes.md)). The sandbox is what still holds.

## Sources

Read on 2026-12-18.

- Claude Code sandboxing: https://code.claude.com/docs/en/sandboxing
- Codex sandboxing: https://developers.openai.com/codex/concepts/sandboxing
- VS Code Workspace Trust: https://code.visualstudio.com/docs/editing/workspaces/workspace-trust
- MCPoison, CVE-2025-54136 (Check Point): https://research.checkpoint.com/2025/cursor-vulnerability-mcpoison/
- CVE-2025-54136 (NVD): https://nvd.nist.gov/vuln/detail/CVE-2025-54136
- Claude Code project files, CVE-2025-59536 (Check Point): https://research.checkpoint.com/2026/rce-and-api-token-exfiltration-through-claude-code-project-files-cve-2025-59536/
- Claude Code advisory GHSA-mmgp-wc2j-qcv7: https://github.com/anthropics/claude-code/security/advisories/GHSA-mmgp-wc2j-qcv7
- Claude Code authentication and credential storage: https://code.claude.com/docs/en/authentication
- Anthropic sandbox runtime v0.0.84, nested Seatbelt: https://github.com/anthropics/sandbox-runtime
- claude-agent-acp v0.118.1: https://github.com/agentclientprotocol/claude-agent-acp
- codex-acp v2.16.1, `docs/permission-profiles.md`: https://github.com/agentclientprotocol/codex-acp
- Codex rust-v0.178.0, `sandboxing/src/seatbelt.rs` and `config/src/types.rs`: https://github.com/openai/codex
- Gemini CLI v0.74.1, `packages/cli/src/config/sandboxConfig.ts`: https://github.com/google-gemini/gemini-cli
- `sandbox-exec` man page on macOS 26.5.1: "DEPRECATED"
- Apple forum, SBPL isn't for third-party use: https://developer.apple.com/forums/thread/777509
- Apple forum, Node under Seatbelt on macOS 26.6: https://developer.apple.com/forums/thread/854443
- Endpoint Security `es_new_descendants_client`: https://developer.apple.com/documentation/endpointsecurity/es_new_descendants_client(_:_:)
- claude-agent-acp v0.118.1 passes `_meta.claudeCode.options` through: https://github.com/agentclientprotocol/claude-agent-acp
- Codex Seatbelt, `codex-rs/sandboxing/src/seatbelt.rs`: https://github.com/openai/codex
- Antigravity CLI permissions: https://antigravity.google/docs/cli-permissions
- Cursor sandbox reference: https://cursor.com/docs/reference/sandbox.md

## Open

- **Codex profile.** Check that a Codex permission profile can turn its sandbox off and still ask before each action. Codex's Full access turns the sandbox off too, but it never asks, so your rules wouldn't hold.
- **Bot logins.** Each bot can read its agent's login. Decide if bots get a separate token that tako keeps out of the sandbox. That would change the login rule in [0003](0003-agents.md).
- **Test on a Mac.** Run each shipped agent under the bot profile, outside any other sandbox. Check that it starts, signs in, refreshes its token, and reaches its API. One report says Node 22 crashes at start under a strict profile on macOS 26.6.
