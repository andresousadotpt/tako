# 0020 Agent profiles pass deny rules and isolation through `_meta`, args, env, or a file

**Status:** Accepted · 2026-12-19

## Context

An [agent profile](0003-agents.md#agent-profiles) holds what differs per agent. Today it can pass deny rules only through `_meta` on `session/new`, and its `isolate` field holds Claude Code's own options. That fits Claude Code only.

The agents in [0019](0019-shipped-agents.md) take deny rules and isolation in four ways:

| Way                          | Deny rules                                 | Isolate                                  |
| ---------------------------- | ------------------------------------------ | ---------------------------------------- |
| `_meta` on `session/new`     | Claude Code                                | Claude Code                              |
| Start flags                  | GitHub Copilot CLI (`--deny-tool`)         | Gemini CLI, Kiro CLI, GitHub Copilot CLI |
| Environment variables        | OpenCode (`OPENCODE_CONFIG_CONTENT`, JSON) | OpenCode, Grok Build                     |
| A file named in a start flag | Gemini CLI (`--policy`, TOML)              | None                                     |

- `sandbox.on` and `sandbox.off` already take `args`, `env`, or `meta` ([0003](0003-agents.md#sandbox)).
- Each arm runs in its own process ([0002](0002-process-model.md)). So start flags and environment variables apply to one arm only.
- tako never writes into agent folders on its own ([0012](0012-mcp-servers.md)). A file tako writes for an arm must live in tako's own folder.

## Decision

`deny` and `isolate` pass their values the same way `sandbox` does: `meta`, `args`, or `env`. `deny` can also write a file. tako's code still never names an agent.

### `isolate`

`isolate` takes `meta`, `args`, and `env`, like `sandbox.on`. `{servers}` stands for the names of the MCP servers tako sends.

```yaml
name: claude-code
isolate:
    meta:
        claudeCode.options.strictMcpConfig: true
        claudeCode.options.settingSources: []
---
name: gemini
isolate:
    args: ["--allowed-mcp-server-names", "{servers}", "-e", "none"]
---
name: opencode
isolate:
    env:
        OPENCODE_DISABLE_PROJECT_CONFIG: "1"
        OPENCODE_DISABLE_CLAUDE_CODE: "1"
```

### `deny`

The rule templates stay: `run`, `edit`, `read`, `fetch`, and `mcp`. A new `pass` field says how the rules reach the agent. It takes one of four forms.

| `pass` | What tako does                                                                          | Example agent      |
| ------ | --------------------------------------------------------------------------------------- | ------------------ |
| `meta` | Puts the list of rules at this `_meta` path on `session/new`                            | Claude Code        |
| `arg`  | Adds this start flag once per rule. `{rule}` is the rule                                | GitHub Copilot CLI |
| `env`  | Sets these variables. `{rules}` is every rule, joined with `join`                       | OpenCode           |
| `file` | Writes `text` to a file in the arm's tako folder, then adds `arg`. `{file}` is its path | Gemini CLI         |

Two more fields:

- `join`: what goes between rules in `{rules}`. The default is a new line.
- `escape`: `json` or `toml`. tako escapes each value from a rule, like `{cmd}`, before it fills the template. The default is none.

```yaml
name: claude-code
deny:
    pass:
        meta: claudeCode.options.disallowedTools
    run: "Bash({cmd})"
    edit: "Edit(/{path})"
---
name: copilot
deny:
    pass:
        arg: "--deny-tool={rule}"
    run: "shell({cmd})"
    edit: "write({path})"
---
name: opencode
deny:
    pass:
        env:
            OPENCODE_CONFIG_CONTENT: '{"policies":[{rules}]}'
    join: ","
    escape: json
    run: '{"action":"tool.use","resource":"shell:{cmd}","effect":"deny"}'
---
name: gemini
deny:
    pass:
        file:
            text: "{rules}"
            arg: "--policy={file}"
    escape: toml
    run: "[[rule]]\ncommandPrefix = \"{cmd}\"\ndecision = \"deny\""
```

The examples show one or two rule types each. [0019](0019-shipped-agents.md#deny-rules-and-isolation) holds every agent's syntax.

- **The file** lives in the arm's temp folder, `$TMPDIR/tako/arms/<arm>/` ([TDD 0005](../tdds/0005-agents.md#start-plan)), never in an agent folder or a repo. tako deletes it when the arm stops.
- **Whole tools.** `tools` came later, for arms that leave a tool out ([0003](0003-agents.md#deny)). Its names go the same way as the rules.
- **No `pass`, no rules.** A profile with no `deny` gets none, and tako warns, like today ([0013](0013-permission-modes.md#how-tako-applies-rules)).

## Options

| Option                                                | Verdict                                                                                                  |
| ----------------------------------------------------- | -------------------------------------------------------------------------------------------------------- |
| **`meta`, `args`, `env`, and `file`, with templates** | **Chosen.** Covers every shipped agent. Same shape as `sandbox`. Still no agent names in tako's code     |
| Keep `_meta` only                                     | No: only Claude Code gets deny rules and isolation. Four more agents could have them                     |
| Write rules into each agent's own config files        | No: breaks the rule that tako never writes agent folders. It also changes the agent for you outside tako |
| A Rust module per agent that writes its format        | No: tako's code would name agents. A new agent would need a tako release                                 |

## Consequences

- **Good:** deny rules hold in Auto review and Full access on Claude Code, Gemini CLI, OpenCode, and GitHub Copilot CLI, not only Claude Code.
- **Good:** a new agent with any of these four ways needs a profile, not code.
- **Cost:** templates for JSON and TOML are harder to read than one line. A bad template breaks the agent's start. tako checks each shipped profile in CI with a sample rule of each type.
- **Risk:** a rule value with quotes or new lines could break out of its template. `escape` covers JSON and TOML. tako refuses a value with a new line when `escape` is none.

## Sources

- Gemini CLI policy engine, v0.74.1: https://github.com/google-gemini/gemini-cli/blob/v0.74.1/docs/reference/policy-engine.md
- OpenCode policies and `OPENCODE_CONFIG_CONTENT`, v2.6.4: https://github.com/anomalyco/opencode
- Copilot CLI command reference, `--deny-tool`: https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-command-reference
- Claude Agent SDK options: https://code.claude.com/docs/en/agent-sdk/typescript.md
