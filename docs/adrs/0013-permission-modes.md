# 0013 Permission modes: five modes and one rule list, for sessions and bots

**Status:** Accepted · 2026-12-18

## Context

Every session and every bot needs a permission mode. In a session you can answer a prompt. A bot runs while you're away, so it can't ask ([Bots](../product/bots/README.md)). You want to pick a mode, and add rules for single actions, like "always allow `npm test`".

What limits the choice:

- **Each agent has its own modes.** They don't line up, and "Auto" means something different in each one.

    | Level                         | Claude Code         | Codex                   | Antigravity      | Grok Build       |
    | ----------------------------- | ------------------- | ----------------------- | ---------------- | ---------------- |
    | Read and plan only            | `plan`              | none                    | `strict`, close  | none             |
    | Ask before acting             | `default` (Manual)  | `read-only`             | `default`        | `ask`            |
    | Edit files without asking     | `acceptEdits`       | `workspace-write`       | `accept-edits`   | `acceptEdits`    |
    | Auto: an AI reviewer approves | `auto`              | `agent` ("Auto review") | `auto`           | `auto`           |
    | Full access                   | `bypassPermissions` | `agent-full-access`     | `always-proceed` | `always-approve` |

- **Each agent has its own rule syntax.** Claude Code: `Bash(npm run *)`, `Edit(src/**)`, `mcp__server__tool`, checked deny, then ask, then allow. Codex: `prefix_rule(...)` in Starlark, for commands only. Antigravity: `command(...)`, `write_file(...)`, `mcp(server/tool)`. Grok Build: `Bash(rm -rf *)`, `Edit(**/*.rs)`, `MCPTool(server__tool)`, with deny. [0019](0019-shipped-agents.md#deny-rules-and-isolation) lists every shipped agent's syntax.
- **What every tool agrees on.** Three to five modes. Rules at global and project scope. Deny beats allow.
- **ACP.** A client sets the mode with `session/set_config_option` (category `mode`). `session/set_mode` is the older call. Before the agent acts, it sends `session/request_permission`, and the client answers `allow_once`, `allow_always`, `reject_once`, or `reject_always`. The agent keeps "always" answers.
- **Adapters.** `claude-agent-acp` v0.118.1 offers `default`, `acceptEdits`, `plan`, `auto` (only on models that support it), and `bypassPermissions`. `codex-acp` v2.16.1 offers `read-only`, `workspace-write`, `agent` (Auto review), and `agent-full-access`, plus your own Codex permission profiles. It starts in Auto review unless the client picks a mode.
- **Checked by running both adapters** on 2026-12-19 ([0003](0003-agents.md#spike-results)). Both list their modes in the `mode` config option, with the IDs above. Claude Code started in `auto`, and Codex in `agent`. `claude-agent-acp` refused a command in `_meta` `claudeCode.options.disallowedTools` without a permission request. `codex-acp` also has a `collaboration_mode` option, `default` or `plan`, apart from `mode`.
- **Unattended runs.** Claude Code's `dontAsk` refuses anything that would prompt. Antigravity's headless mode does the same and keeps going. Copilot's coding agent never prompts: a blocked action becomes a warning in the PR.
- **tako's rules.** tako never writes into agent folders on its own ([0012](0012-mcp-servers.md)). Today tako shows the agent's prompts and adds no gates of its own ([Workspace](../product/workspace.md#bring-your-own-agents)).

## Decision

Sessions and bots use the same five modes, plus one list of allow, ask, and deny rules. tako sets the mode over ACP, and answers permission requests from your rules.

### Modes

| Mode         | What it does                                     | Claude Code         | Codex                                       | Antigravity                            | OpenCode            |
| ------------ | ------------------------------------------------ | ------------------- | ------------------------------------------- | -------------------------------------- | ------------------- |
| Read only    | Reads and plans. Changes nothing                 | `plan`              | `read-only`, and tako refuses every request | `plan`, and tako refuses every request | `tako-read-only`    |
| Ask          | Asks before each action your rules don't cover   | `default`           | `read-only`                                 | `default`                              | `tako-ask`          |
| Accept edits | Edits files in the worktree. Asks for the rest   | `acceptEdits`       | `workspace-write`                           | `default`, and tako allows edits       | `tako-accept-edits` |
| Auto review  | The agent's own AI reviewer approves each action | `auto`              | `agent`                                     | None                                   | None                |
| Full access  | Does anything without asking                     | `bypassPermissions` | `agent-full-access`                         | None                                   | `build`             |

OpenCode's three `tako-` modes are config that tako sends at the start ([0019](0019-shipped-agents.md#opencodes-modes)). [0019](0019-shipped-agents.md#three-agents-that-ask-about-every-edit) has the modes of Gemini CLI and GitHub Copilot CLI too.

- **Names.** "Full access" is the mode that trusts everything. "Auto review" is the mode where an AI reviewer approves, like Cursor's Auto-review. It isn't called "Auto", because in tako [Auto](../loops/README.md#pick-a-loop) is the loop choice.
- **Only real modes.** tako shows the modes the agent lists in its config options. A mode the agent doesn't offer is grayed out, with the reason. tako never maps it to a different mode, but for one case: Accept edits on an agent whose own mode for it would skip your deny rules, or that has none. The agent then stays in its Ask mode, and tako allows the edits in the arm's folder ([0019](0019-shipped-agents.md#three-agents-that-ask-about-every-edit)).
- **Always set.** tako sets the mode when every session starts. It never keeps the agent's own start mode: `codex-acp`, for example, starts in Auto review.
- **Default for sessions: Accept edits.** Arms edit their own [worktree](../product/sessions.md#a-task-across-repos), never your files. You review every change in the diff, where you compare it with your prediction. A prompt per edit, across parallel arms, slows you down and teaches nothing. Commands, the network, and files outside the worktree still ask, unless your agent settings let a [command in the agent's sandbox](#commands-in-the-agents-sandbox) run without asking. You change the default in Settings, and the mode of one session from its header.
- **Ask in a folder with no commit.** There, an arm works right in your folder, not in a worktree. So a session starts in Ask when one of its folders is a [plain folder](../product/sessions.md#with-no-repo). A scratch folder has none of your files, so it starts in Accept edits. @andresousadotpt decided this on 2026-12-25.
- **Read only in your biggest folders.** In `~`, `~/Documents`, `~/Desktop`, and `~/Downloads` themselves, arms only read. Their subfolders have every mode. @andresousadotpt decided this on 2026-12-25.
- **Separate from the learning dial.** The [learning dial](../planning/risks.md#people-skip-everything) sets how much you learn. The permission mode sets what an agent may do. Ship on the dial never turns on Full access.

### Commands in the agent's sandbox

Your own agent settings decide whether a shell command in the agent's sandbox asks. tako sends nothing about it. tako turns that sandbox on for every session ([0014](0014-trust-sandbox.md#sandbox)).

| Agent       | Sandboxed command                                                                                              | Other requests                                                                                                                                                                                      |
| ----------- | -------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Claude Code | Asks by default. Runs without asking if your Claude Code settings set `sandbox.autoAllowBashIfSandboxed: true` | The profile sets `allowUnsandboxedCommands: false`, so no command leaves the sandbox. A host the sandbox doesn't allow asks, with `host`, which `fetch(...)` rules match                            |
| Codex       | Runs without asking                                                                                            | Ask (`read-only`) and Accept edits (`workspace-write`) both use Codex's approval policy `on-request`, with no network. A command that needs the network, or a write the sandbox doesn't allow, asks |

- **When a sandboxed command runs without asking,** Ask mode and your allow and ask rules cover only the rest: a shell command that leaves the agent's sandbox, a network request from a sandboxed command, and every action that isn't a shell command, like file edits, web fetches, and MCP tools.
- **Deny rules still hold** on an agent whose profile has [`deny`](0003-agents.md#deny). tako passes them at the start, through the [deny hand-off](../tdds/0006-gates.md#deny-hand-off), and the agent checks them before it runs a sandboxed command. On an agent without `deny`, like Codex, a `run(...)` deny rule holds only for a command that leaves the sandbox.
- **Bots** in tako's sandbox run with the agent's sandbox off, so every command asks, and your rules decide. A bot in the agent's own sandbox, like a Codex bot or a bot in the [fallback](0014-trust-sandbox.md#sandbox), works like a session.

### Rules

You write rules once, in tako's own format. Deny beats ask, and ask beats allow.

```yaml
permissions:
    allow:
        - run(npm test *)
        - edit(src/**)
        - mcp(linear/list_issues)
    ask:
        - run(git push *)
    deny:
        - read(.env)
        - fetch(*.internal.example.com)
```

| Rule            | Matches                      |
| --------------- | ---------------------------- |
| `run(cmd *)`    | A shell command, by prefix   |
| `edit(path)`    | Writing a file, by glob      |
| `read(path)`    | Reading a file, by glob      |
| `fetch(host)`   | A web request, by domain     |
| `mcp(srv/tool)` | An MCP tool. `srv/*` for all |

| Scope  | File                                         |
| ------ | -------------------------------------------- |
| Global | `~/.tako/settings.yaml`, under `permissions` |
| Repo   | `.tako/permissions.yaml`                     |
| Bot    | The bot's file, under `permissions`          |
| Arm    | The arm's file, under `permissions`          |

- **Shipped defaults.** tako ships default deny rules, like `run(git push *)` and `read(~/.ssh/**)`. See [0014](0014-trust-sandbox.md).
- **Tools per arm.** An arm's rules are how tako limits its tools. tako can't remove an agent's built-in tools over ACP, so it refuses the calls the rules deny ([RFC 0001](../rfcs/0001-token-use.md)).

### How tako applies rules

1. **In Ask and Accept edits,** every request passes through tako. tako answers `allow_once` or `reject_once` from your rules. It shows you the rest. This works on every ACP agent, with no agent-specific code. When the profile has [`deny`](0003-agents.md#deny), tako also passes the deny rules at the start, as in step 2. The agent doesn't ask about everything, like a [command in its sandbox](#commands-in-the-agents-sandbox), and changing the mode can't add them later ([TDD 0006](../tdds/0006-gates.md#deny-hand-off)).
2. **In Auto review and Full access,** the agent doesn't ask, so tako never sees the request. tako passes deny rules to the agent at the start, through the agent profile's [`deny`](0003-agents.md#deny) field. Every shipped profile but Codex's has one ([0019](0019-shipped-agents.md#deny-rules-and-isolation)). For an agent without it, tako warns that deny rules don't hold in these modes.
3. **"Always allow"** on a prompt adds a rule to tako's list. tako asks: global or repo, like for skills. It answers the agent `allow_once`, so the rule lives in tako, not in the agent.

### Bots

- **Start mode:** Ask, with the bot's rules. With no one to answer, that means: do what the rules allow, refuse the rest.
- **Not covered:** tako answers `reject_once`, and the bot goes on. The report lists what was blocked, with **Allow and run again**.
- **Auto review and Full access** need an explicit `mode:` in the bot's file. tako shows a warning on that bot.

## Options

| Option                                                   | Verdict                                                                                                  |
| -------------------------------------------------------- | -------------------------------------------------------------------------------------------------------- |
| **Five modes and tako's own rules, answered by tako**    | **Chosen.** One list of rules works on every ACP agent. The modes match what agents offer                |
| Call full trust "Auto"                                   | No: Claude Code, Antigravity, and Grok Build use Auto for an AI reviewer. Codex uses it for its default  |
| Call the AI reviewer mode "Auto"                         | No: Auto is already tako's loop choice. One name, one meaning                                            |
| Show each agent's own modes and rules                    | No: a bot or arm moved to another agent would change behavior. You'd learn four syntaxes                 |
| Write tako's rules into each agent's config              | No: tako would write into agent folders on its own                                                       |
| Sessions start in Ask                                    | No: arms edit only their worktree, and you review the diff anyway. A prompt per edit slows parallel arms |
| Bots pause and wait for you when a request isn't covered | No: a bot would stop at night for one command. Refuse, report, and run again is what other tools do      |

## Consequences

- **Good:** one rule list for every agent, session, and bot.
- **Good:** bots are safe by default: they do only what you allowed.
- **Cost:** tako now adds its own gate in Ask and Accept edits. Update [Workspace](../product/workspace.md#bring-your-own-agents), [Settings](../product/settings.md#agents-and-models), [Sessions](../product/sessions.md), [Bots](../product/bots/README.md), and the glossary.
- **Risk:** in Auto review and Full access, deny rules hold only on agents whose profile has a `deny` field: every shipped one but Codex. Fallback: tako warns on the mode picker.
- **Risk:** agent modes change often. tako reads the modes each agent lists, so it never shows one the agent dropped.
- **Risk:** in Ask and Accept edits, a shell command in the agent's sandbox can run with no prompt: on Codex always, and on Claude Code if your settings allow it. Your allow and ask rules don't see it. It can change any file the sandbox lets it write. You see those changes in the diff. See [Commands in the agent's sandbox](#commands-in-the-agents-sandbox).

## Changes

- **2026-12-30:** @andresousadotpt decided that an agent can stay in its Ask mode in Accept edits, while tako allows the edits in the arm's folder. Gemini CLI, Antigravity CLI, and GitHub Copilot CLI do it, since their own mode would skip deny rules, or doesn't exist. See [Modes](#modes).
- **2026-12-20:** @andresousadotpt decided that arms follow your own agent settings for a command in the agent's sandbox. A real run showed a Claude Code arm and a Codex arm in Ask mode run `python3 -c 'print(6*7)'` with no prompt, so tako's rules never saw it. Codex runs a sandboxed command without asking. Claude Code asks by default, but the Claude Code settings in that run set `autoAllowBashIfSandboxed: true`. tako's profiles send nothing for it ([#113](https://github.com/andresousadotpt/tako/issues/113)).
- **2026-12-25:** @andresousadotpt decided that a session starts in Ask in a folder with no commit, and that arms only read in your home folder, Documents, Desktop, and Downloads themselves. See [Modes](#modes) and [RFC 0002](../rfcs/0002-no-repo.md).

## Sources

Read on 2026-12-18.

- ACP schema v1.39.0, session config options and `request_permission`: https://github.com/agentclientprotocol/agent-client-protocol
- claude-agent-acp v0.118.1, `src/session-mode.ts`: https://github.com/agentclientprotocol/claude-agent-acp
- codex-acp v2.16.1, `src/AgentMode.ts` and `docs/permission-profiles.md`: https://github.com/agentclientprotocol/codex-acp
- Both adapters run over ACP on 2026-12-19: [ADR 0003 spike results](0003-agents.md#spike-results)
- Claude Code permission modes: https://code.claude.com/docs/en/permission-modes
- Claude Code permission rules: https://code.claude.com/docs/en/permissions
- Codex approvals and security: https://learn.chatgpt.com/docs/agent-approvals-security
- Codex rules: https://learn.chatgpt.com/docs/agent-configuration/rules
- Antigravity CLI permissions: https://antigravity.google/docs/cli-permissions
- Antigravity headless mode: https://antigravity.google/docs/cli/headless/
- Grok Build permissions: https://docs.grok.com/build/features/permissions.md
- Zed tool permissions: https://zed.dev/docs/ai/tool-permissions
- Copilot coding agent firewall: https://docs.github.com/en/copilot/how-tos/use-copilot-agents/coding-agent/customize-the-agent-firewall

Read on 2026-12-20, for [Commands in the agent's sandbox](#commands-in-the-agents-sandbox):

- Agent SDK 0.3.347, `sdk.d.ts`, `sandbox.autoAllowBashIfSandboxed`: "approve a Bash command that will run inside the sandbox without a permission prompt, unless a deny rule, a command-specific ask rule or a safety check stops it. Default: false". The Claude Code 2.1.347 program in `@anthropic-ai/claude-agent-sdk-darwin-arm64` 0.3.347 holds the same text: https://www.npmjs.com/package/@anthropic-ai/claude-agent-sdk/v/0.3.347
- claude-agent-acp v0.118.1 passes `_meta.claudeCode.options.sandbox` to the Agent SDK's `sandbox` option, sets no sandbox value of its own, and loads your settings with `settingSources: ["user", "project", "local"]` (npm tarball, `dist/v1/acp-agent.js`): https://github.com/agentclientprotocol/claude-agent-acp/tree/v0.118.1
- Claude Code Bash sandboxing, how permissions and sandboxing work together: https://code.claude.com/docs/en/sandboxing
- Claude Code sandbox modes, "Regular permissions is the default", and auto-allow: https://code.claude.com/docs/en/sandbox-setup
- codex-acp v2.16.1, `src/AgentMode.ts`: `read-only` and `workspace-write` use `approvalPolicy: "on-request"` and `networkAccess: false`: https://github.com/agentclientprotocol/codex-acp/blob/v2.16.1/src/AgentMode.ts
- Codex approvals, `on-request`: "commands allowed by the sandbox can run without approval": https://learn.chatgpt.com/docs/agent-approvals-security
