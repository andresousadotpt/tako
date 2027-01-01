# 0024 Arm and loop files: one job per arm, one list of stages per loop

**Status:** Accepted · 2026-12-27

This ADR fixes the fields of an arm file and a loop file. You and your team write these files, and keep them in repos, so a later change would break them.

## Context

Other docs already decide a part of it:

- An arm is YAML or Markdown, and a loop is YAML. Both are global or in the repo ([Arms](../product/arms.md#custom-arms), [Loops](../loops/README.md#custom-loops)).
- `model` has three parts, in an arm, a loop, or a stage ([0016](0016-model-settings.md)).
- An arm limits its tools with permission rules ([0013](0013-permission-modes.md#rules)).
- A bot's `name` is in kebab-case and matches its file ([0018](0018-bot-files.md#bot-file)).
- **Go** holds only the arms that write. The arms that only read start at once ([TDD 0014](../tdds/0014-plan-compare.md#open)).

What others do, read on 2026-12-27:

| Tool           | Arm file                                                                  | Order of work                                                                 |
| -------------- | ------------------------------------------------------------------------- | ----------------------------------------------------------------------------- |
| Claude Code    | Markdown. `name`, `description`, `tools`, `model`. The body is the prompt | A JavaScript file that starts agents                                          |
| GitHub Copilot | Markdown. `description`, `tools`, `model`. The body is the prompt         | None in the file                                                              |
| OpenCode       | Markdown. `description`, `model`, `permissions`. The body is the prompt   | None in the file                                                              |
| Codex          | TOML. `name`, `description`, `developer_instructions`                     | None in the file                                                              |
| GitLab Flows   | A component in the flow's YAML file                                       | A list of components, plus a list of routes. A person can approve between two |
| Goose          | YAML. `instructions`, `prompt`, `settings`                                | One recipe with a `retry` of at most `max_retries`                            |

Every tool puts the arm's prompt, tools, and model in one file. No two agree on the order of work.

[Screens 13](../../design/previews/build-your-own/13-arms.png) and [14](../../design/previews/build-your-own/14-loop-canvas.png) show both files. They're older than ADRs 0016 and 0018, so their YAML differs from this page. See [What changes on the screens](#what-changes-on-the-screens).

## Decision

An arm file holds one job. A loop file holds a list of stages. Each entry of the list is a stage with arms, or a gate that waits for you.

### Arm file

`.tako/arms/rollback-check.md`:

```markdown
---
name: rollback-check
shown_name: Rollback check
tools: [read]
model:
    agent: claude-code
    name: sonnet
    effort: low
stage: review
when:
    changes: [migrations/**]
---

Every migration needs a down step. List any that don't.
```

| Field         | What it holds                                                                     | If you leave it out                 |
| ------------- | --------------------------------------------------------------------------------- | ----------------------------------- |
| `name`        | Kebab-case. Must match the file name                                              | Required                            |
| `shown_name`  | The name tako shows, up to 40 characters                                          | tako shows `name`                   |
| `tools`       | What the arm may use: `read`, `edit`, `run`, `fetch`, `mcp`                       | `[read]`                            |
| `permissions` | `allow`, `ask`, and `deny` rules ([0013](0013-permission-modes.md#rules))         | Only your global and repo rules     |
| `model`       | A model setting ([0016](0016-model-settings.md))                                  | The loop's, the session's, or yours |
| `replaces`    | The name of the arm whose place it takes, in every loop                           | It replaces none                    |
| `stage`       | The stage it joins, in every loop that has one with this name                     | It runs only in loops that name it  |
| `when`        | `changes`: file patterns. The arm runs only when the task changed a matching file | It always runs                      |
| `output`      | `plan`: the arm writes the plan's steps                                           | It only hands off                   |
| `prompt`      | The arm's role. Only in a `.yaml` file. In a `.md` file, the body is the prompt   | Required in a `.yaml` file          |

- **`tools` takes away.** The five words are the [rule types](0013-permission-modes.md#rules). What the list leaves out is denied for this arm. A tool in the list still follows your mode and your rules, so it never gives an arm more than you allow.
- **tako's own tools always work,** like search, with any `tools`.
- **Every arm gets the [writing rule](../product/arms.md#the-writing-rule)** and hands off in the same way ([0017](0017-handoffs.md)). No field turns that off. Only the Coach and the Scribe hand nothing off, because they [work beside the loop](../tdds/0022-learning-gates.md#the-guess).

### Loop file

`.tako/loops/careful.yaml`:

```yaml
name: careful
shown_name: Careful
intent: feature
learning: full
model:
    name: sonnet
    effort: medium
stages:
    - stage: read
      arms: [reader, researcher]
    - stage: predict
    - stage: plan
      arms: [splitter]
      prompt: Put each migration in a step of its own.
    - gate: plan
    - stage: write
      arms: [writer]
      per: repo
    - stage: review
      model:
          name: opus
          effort: high
      arms: [reviewer, skeptic]
      on_fail:
          back_to: write
          max: 2
    - stage: compare
    - stage: keep
```

| Field        | What it holds                                                            | If you leave it out           |
| ------------ | ------------------------------------------------------------------------ | ----------------------------- |
| `name`       | Kebab-case. Must match the file name. `/careful` in a prompt picks it    | Required                      |
| `shown_name` | The name tako shows, up to 40 characters                                 | tako shows `name`             |
| `intent`     | The [intent](../loops/README.md#read-the-prompt) that makes Auto pick it | Auto never picks it           |
| `learning`   | `auto`, `full`, or `none`                                                | `auto`: the dose grid decides |
| `model`      | A model setting for all its arms                                         | The session's, or yours       |
| `stages`     | The list, in order                                                       | Required                      |

An entry has either `stage` or `gate`:

| Field      | Goes with | What it holds                                                                                                                                        |
| ---------- | --------- | ---------------------------------------------------------------------------------------------------------------------------------------------------- |
| `stage`    |           | Its name, in kebab-case. No two in one loop are the same                                                                                             |
| `arms`     | `stage`   | The arms that run in it, at the same time                                                                                                            |
| `prompt`   | `stage`   | What the arms do in this stage of this loop. Each arm gets it after its own prompt                                                                   |
| `per`      | `stage`   | `repo`: each arm runs once per repo. `step`: once per plan step. Left out: once                                                                      |
| `model`    | `stage`   | A model setting for its arms                                                                                                                         |
| `on_fail`  | `stage`   | `back_to`: an earlier stage. `max`: how many times, 1 to 5                                                                                           |
| `question` | `stage`   | Only on `predict`. One line of up to 120 characters that you answer before you see the result ([TDD 0022](../tdds/0022-learning-gates.md#the-guess)) |
| `gate`     |           | `plan`: waits until you press **Go**. `check`: waits until you press **Continue**                                                                    |
| `text`     | `gate`    | Only with `check`. One line of up to 120 characters that says what to do, like "Write the change, then press Continue."                              |

- **`predict`, `compare`, and `keep`** are stages that tako runs itself. They take no other field, except `question` on `predict`.
- **`pretest`, `explain`, `due`, and `close`** are also stages that tako runs itself, but only in a learning session. In any other task, tako goes past them. They take no other field. A stage with one of these names that has `arms` is a stage like any other. @andresousadotpt added these four on 2026-12-29, for [TDD 0028](../tdds/0028-learning-session.md#the-loop-file).
- **`trace`** works the same way: tako runs it, and only in a learning session. @andresousadotpt added it on 2027-01-01, for [TDD 0029](../tdds/0029-trace.md#when-it-runs).
- **Every other stage** needs `arms`.
- **`prompt` gives one arm different work in each loop.** The Splitter plans code changes in the feature loop, and ideas to test in the debug loop. Trials with a real agent showed that it planned a code change in every loop without it. @andresousadotpt added this field on 2026-12-27.
- **A gate holds everything after it.** So the arms that only read go before `gate: plan`, and the arms that write go after it.
- **No `gate: plan`:** nothing waits for **Go**. That fits a loop with no arm that writes, like research, and the urgent loop.

### Which file wins

Two files can have the same name. The nearest one wins: the repo's, then yours, then the one tako ships. Your own `reviewer.md` is your version of the Reviewer.

- **A repo's arm runs only in that repo.** In a session with two repos, each uses its own.
- **`replaces` works after that,** once. When two arms replace the same one, the repo's wins over yours. Two in the same place are an error, and neither replaces it.

### Mistakes

A `README.md` in the folder isn't an arm, so tako skips it. A field that isn't on this page is an error, and tako doesn't use the file. A typo in `tools` could otherwise give an arm more than you meant. [`tako check`](../tdds/0003-storage.md#tako-check) shows the line.

### What changes on the screens

| Today on screens 13 and 14     | Here                                    | Why                                                               |
| ------------------------------ | --------------------------------------- | ----------------------------------------------------------------- |
| `name: Rollback check`         | `name: rollback-check` and `shown_name` | Same as bots. Other files need one exact name                     |
| `model: sonnet`, `effort: low` | A `model` block                         | ADR 0016                                                          |
| `tools: [read, search]`        | `tools: [read]`                         | The words of the permission rules. Searching is reading           |
| `when: changes in migrations/` | `when: { changes: [migrations/**] }`    | tako can check a pattern, not a sentence                          |
| `- read: [reader, researcher]` | `- stage: read` and `arms: […]`         | One shape for short and long stages, and a clear error for a typo |
| `- gate: you approve plan`     | `- gate: plan`                          | Same reason                                                       |

The picture parts of both screens stay. @andresousadotpt accepted this ADR and these changes on 2026-12-27.

## Options

| Option                                                    | Verdict                                                                                                 |
| --------------------------------------------------------- | ------------------------------------------------------------------------------------------------------- |
| **A list with `stage:` and `gate:`**                      | **Chosen.** Each entry says what it is. The canvas and a person read the same words                     |
| `- read: [reader]`, as on screen 14                       | No: shorter, but the stage's name takes the place of a field. `per:` next to it reads as a second stage |
| Nodes and arrows, like GitLab Flows                       | No: a person can't read the order from the file. Our loops go one way, with one way back                |
| A script, like Claude Code's workflows                    | No: tako couldn't draw it on the canvas, and a repo's loop would be code that runs                      |
| **`tools` as five words, and `permissions` for the rest** | **Chosen.** The same words and rules everywhere, on every agent                                         |
| Each agent's own tool names                               | No: an arm moved to another agent would lose its limits                                                 |
| **An unknown field is an error**                          | **Chosen.** Agent profiles do the same                                                                  |
| Ignore an unknown field                                   | No: `tool: [read]` would do nothing, and you wouldn't know                                              |

## Consequences

- **Good:** a loop reads from top to bottom, in the file and on the canvas.
- **Good:** your team's arms and loops keep the same limits on every agent.
- **Cost:** a stage takes two lines where screen 14 has one.
- **Cost:** a new field in a later tako is an error in an older one. The message says to update tako.
- **Risk:** on an agent with no `deny` in its profile, like Codex, tako can't deny a whole tool. Fallback: an arm without `edit` runs there in Read only mode ([TDD 0019](../tdds/0019-arms-and-loops.md#tools)).

## Sources

Read on 2026-12-27.

- Claude Code subagents, frontmatter fields: https://code.claude.com/docs/en/sub-agents
- Claude Code dynamic workflows: https://code.claude.com/docs/en/workflows
- GitHub Copilot custom agents configuration: https://docs.github.com/en/copilot/reference/custom-agents-configuration
- OpenCode agents: https://opencode.ai/docs/agents
- Codex subagents, custom agent file schema: https://developers.openai.com/codex/subagents
- GitLab Flow Registry Framework v1 (beta): https://docs.gitlab.com/ee/user/duo_agent_platform/flows/claude-edit-v1-flow-registry.html
- Goose recipe reference: https://goose-docs.ai/docs/guides/recipes/recipe-reference
