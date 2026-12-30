# 0008 Session view: arms, permission prompts, modes, and models in the app

**Status:** Accepted · 2026-12-20

## Context

`takod` runs arms, answers permission prompts, sets modes and models, and pauses on rate limits ([TDD 0005](0005-agents.md), [TDD 0006](0006-gates.md)). The app shows none of it yet. When you pick a session, the main area shows an empty state ([`main_area.rs`](../../crates/app/src/main_area.rs)). This TDD plans the **session view**: the app screen for one session, with its arms, their output, and the controls for them.

Each M2 issue below has its `takod` side built. Each says "Still open: the app UI":

| Issue | What the app still needs                                                                                  |
| ----- | --------------------------------------------------------------------------------------------------------- |
| #22   | Stream each arm in the app. Show its permission prompts and answer them. Show the rate-limit pause        |
| #23   | Add a folder while the session runs. Stop any arm                                                         |
| #24   | The attach state ("Open in Claude Code's CLI") and the attach button                                      |
| #26   | The mode picker in the session header, with grayed-out modes                                              |
| #27   | The prompt buttons, **Always allow** with the suggested rule, and the deny warning on the mode picker     |
| #31   | Each arm's model label, like "Sonnet 5.5 · low · from the loop", and a model picker when a session starts |

**Not here:**

- **#30.** Its app part is Settings › MCP servers. Issue #13 (M7) builds it, with Settings › Agents and models. The session view shows nothing new for MCP servers.
- **Settings pages.** No M2 issue needs one. The permission rule list, your default model, and your default mode stay in `settings.yaml` until #13 (M7).

It follows these docs:

| Doc                                          | What it decides for this build                                                                                        |
| -------------------------------------------- | --------------------------------------------------------------------------------------------------------------------- |
| [ADR 0001](../adrs/0001-app-shell.md)        | GPUI 0.3.0 and gpui-component 1.2.0, pinned. Long lists draw only the visible rows                                    |
| [ADR 0013](../adrs/0013-permission-modes.md) | Five modes. A mode the agent doesn't offer is grayed out, with the reason. Change one session's mode from its header  |
| [ADR 0016](../adrs/0016-model-settings.md)   | Each arm shows its model, effort, and level. You pick a model for the session                                         |
| [TDD 0002](0002-takod.md)                    | Method names, error codes, the `snake_case` rule                                                                      |
| [TDD 0004](0004-tests.md)                    | UI tests on GPUI's test platform, with the fake `takod`                                                               |
| [TDD 0005](0005-agents.md#interfaces)        | `session.*`, `arm.*`, and `permission.*`. `arm.update` carries ACP's JSON, and the app reads it with the schema types |
| [ADR 0006](../adrs/0006-system.md)           | tako removes secrets from text before it shows it. One redaction function, `tako-redact`                              |
| [TDD 0006](0006-gates.md#always-allow)       | **Allow once**, **Always allow**, and **Deny**. The suggested rule. Global or Repo. The deny warning                  |
| [TDD 0001](0001-token-use.md#ui)             | The arm chip, its context ring, and the paused text. This TDD builds the chip. TDD 0001 adds the ring later           |
| [Design](../../design/README.md)             | Screens 1 (Workspace), 8 (New session), 10 (Plan), and 36 (Model picker), and the fixes for them                      |

Facts this design starts from, read on 2026-12-20:

- **The app talks to `takod` through the `Takod` trait** ([`takod.rs`](../../crates/protocol/src/takod.rs)). It has the M1 calls and repo trust only. The M2 calls exist on `Client`, not on the trait, so the app can't make them yet. `FakeTakod` implements the same trait.
- **What the app can't get from `takod` today:**
    - `arm.mode`, `arm.model`, and `arm.paused` are notifications only. An app that connects after an arm started never learns its mode, model, or pause. `session.get` doesn't hold them, nor whether an arm is in a turn.
    - `arm.history` holds the agent's updates only. Your own prompts aren't in it, so a transcript loaded later has no questions in it.
    - `permission.asked` holds the tool call and the agent's options. The suggested rule needs the profile's `requests` and the shell splitter, which live in `takod` ([TDD 0006](0006-gates.md#requests)).
    - `agent.list` doesn't say whether a profile has `attach`.
    - A session's model is set only on `session.open`. The CLI opens sessions with no model, so you can't pick one in the app.
- **ACP schema 1.25.0** lists these `SessionUpdate` types: `user_message_chunk`, `agent_message_chunk`, `agent_thought_chunk`, `tool_call`, `tool_call_update`, `plan`, `plan_update`, `plan_removed`, `available_commands_update`, `current_mode_update`, `config_option_update`, `session_info_update`, `usage_update`, and `notice`. A tool call has `toolCallId`, `title`, `kind`, `status` (`pending`, `in_progress`, `completed`, `failed`), `content` (text, a diff, or a terminal), and `locations`. A permission option has `optionId`, `name`, and `kind` (`allow_once`, `allow_always`, `reject_once`, `reject_always`).
- **gpui-component 1.0.0** has what the view needs: `MessageScroller`, a virtual list that follows the end as text streams in, `text::markdown`, `Select`, `Popover`, `HoverCard`, and `Button`. Its icons, like the `Select` chevron, come from `gpui-kit-assets`. The app registers that crate's `Assets` as its asset source, or the icons draw blank (#122). GPUI 0.3.0 has `prompt_for_paths` for the folder picker.

## Goals

- You see each arm's text, thoughts, and tool calls as they stream, within one frame of `arm.update` (#22).
- An app that connects late shows every arm's state, mode, model, pause, open prompts, and transcript, your prompts included (#22).
- You answer a permission prompt with **Allow once**, **Always allow**, or **Deny**. **Always allow** shows the suggested rule, lets you edit it, and writes it to the scope you pick (#22, #27).
- The header switch changes the session's mode. A mode no arm offers is grayed out, with the reason. Auto review and Full access show the deny warning (#26, #27).
- Each arm's context card shows "Sonnet 5.5 · low · from the session" (#31).
- You pick the agent, model, and effort for the session, before or after its first arm starts. Arms that start after a change use the new model (#31).
- A paused arm shows "Paused: Claude Code limit. Resumes at 14:00", and the text goes away on `arm.resumed` (#22).
- You stop one arm or all arms, and add a folder, from the view (#23).
- An attached arm shows "Open in Claude Code's CLI", and takes no prompt. **Attach** opens the arm in a terminal, or gives you the `tako attach` command (#24, #32).
- Secrets in arm output show as `[REDACTED]`: `takod` removes them before it sends an update.
- Selecting a session stays inside the start budget: the view shows the session before any transcript loads.

## Non-goals

- **Loops, the plan, and the planner.** M4 picks arms from a loop ([TDD 0001](0001-token-use.md#planner)). Until then, you start arms by hand. [TDD 0014](0014-plan-compare.md) adds the plan view and the compare view to the session view.
- **The context ring and token use.** TDD 0001 adds them to the chip.
- **Diffs, the editor, and the terminal pane.** M3 builds them ([ADR 0004](../adrs/0004-code-views.md)). A tool call with a diff shows its path and line counts only. A click on a path in a tool call opens the [editor](0012-editor.md#open-a-file).
- **Predict.** M5.
- **Settings pages,** as above.
- **PTY arms.** They need the terminal pane.

## Design

```
  takod ──notifications──► Connection ──► LiveSessions ──► SessionView
    ▲                          │            (pure state)     │
    └──────── requests ◄───────┴─────────────────────────────┘
                                                    clicks, keys
```

`Connection` already owns the link to `takod`. It routes the new notifications into `LiveSessions`, a plain struct with no GPUI in it. `SessionView` draws the selected session from it, and sends your actions back through `Connection`.

### Parts

| Part              | File in `crates/app/src` | Job                                                                                                                                                                                                       |
| ----------------- | ------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Live sessions     | `live_sessions.rs`       | Per session: its info, arms, open prompts. Per arm: transcript, failure, and how **Start again** goes. No GPUI                                                                                            |
| Transcript        | `transcript.rs`          | Fold ACP updates into entries: your prompt, text, thought, tool call, notice, turn end, new agent session. No GPUI                                                                                        |
| Session view      | `session_view.rs`        | The header, the arm chips, the selected arm's transcript, and the composer                                                                                                                                |
| Session header    | `session_header.rs`      | The parts of the top bar, how they give way, **Stop all** and its question, and the error line under it. `session_view/top_bar.rs` puts them together                                                     |
| New session page  | `new_session/`           | The page behind **New session**: its top bar, the title, and the composer. `folder_menu.rs` is the menu of its folder chip. `layout.rs` places the title and the composer, also in a session with no arms |
| Composer          | `composer.rs`            | The parts both composers draw: the card, the text field, the note, a chip, the send button, and an error line                                                                                             |
| Transcript view   | `transcript_view.rs`     | Draw one transcript row: your prompt, Markdown text, or a folded thought or tool call                                                                                                                     |
| Markdown          | `markdown.rs`            | Rendered Markdown, for the transcript and the message card. It decides which [links](#links-in-messages) open, and shows [no images](#images-in-messages)                                                 |
| Arm ending        | `arm_ending.rs`          | The end of a transcript: a failure with **Start again** and **Ask an agent**, "Starting again…", and the line for a new agent session                                                                     |
| Message card      | `message_card.rs`        | The first message tako wrote for an error, on top of the composer ([TDD 0010](0010-ask-an-agent.md#the-composer))                                                                                         |
| Arm chip          | `arm_chip.rs`            | One arm: its state dot, name, repo badge, and a dot for an open prompt                                                                                                                                    |
| Arm card          | `arm_card.rs`            | The context card for one arm: model label, state, pause, mode note, Cancel, Stop, Attach, and Show the terminal                                                                                           |
| Session status    | `session_status.rs`      | The status line of a session's sidebar row                                                                                                                                                                |
| Rename            | `rename_session.rs`      | The field over a session's title in the sidebar, its hints, and why a title wasn't saved                                                                                                                  |
| Permission prompt | `permission_prompt.rs`   | The prompt, its three buttons, and the **Always allow** rule editor                                                                                                                                       |
| Mode picker       | `mode_picker.rs`         | The header's mode `Select`, and which modes it grays out. The gray-out logic is a pure function                                                                                                           |
| Model picker      | `model_picker.rs`        | The composer's model button and its popover: agent, model, effort                                                                                                                                         |
| Labels            | `labels.rs`              | Every text the view builds from data, like the model label and the paused text. Pure functions                                                                                                            |

`live_sessions.rs` and `transcript.rs` sit in the app's library target (`lib.rs`), like `takod`'s, since they have no GPUI. The program and the tests use them from there.

`main_area.rs` shows `SessionView` in place of today's empty state when you select a session. The trust prompt takes the thread's place, under the session header ([`trust/prompt.rs`](../../crates/app/src/trust/prompt.rs)).

### Data

All of it lives in the app's memory. Only the [editor](0012-editor.md#save) writes files.

```rust
pub struct LiveSessions {
    sessions: BTreeMap<SessionId, LiveSession>,
    prompts: BTreeMap<SessionId, BTreeMap<PermissionId, PermissionAsked>>,
}

pub struct LiveSession {
    info: SessionInfo,
    arms: BTreeMap<ArmId, LiveArm>,
}

pub struct LiveArm {
    transcript: Transcript,
    history: History,
    waiting: Vec<Waiting>,
    failure: Option<Failure>,
}

pub struct Failure {
    failed: ArmFailed,
    at: String,
}

pub enum History { NotLoaded, Loading, Loaded }

pub enum Entry {
    You(String),
    Text(String),
    Thought(String),
    Tool(ToolEntry),
    Notice(String),
    TurnEnded(String),
}
```

- **Open prompts** sit beside the sessions, not in them, so the sidebar can mark a session you haven't opened. Each prompt goes under the `session` that `permission.asked` names.
- **Arm state.** Each arm's state, mode, model, pause, and `in_turn` stay in `info.arms`, the `SessionArm` from `session.get`. `arm.mode`, `arm.model`, `arm.paused`, `arm.resumed`, `arm.failed`, and `arm.stopped` change it there, so each value has one home. The error of a failed turn stays with the transcript until the next `arm.turn_started`. `session.changed` replaces `info` and keeps each listed arm's transcript. An arm that [got no worktree](0005-agents.md#no-worktree) is listed too, with `worktree` and `branch` as `null`. One in a plain folder has `your_folder`. `arm.waits` sets `waits_for`, and the turn's end clears it.
- **Start again.** Your press marks the arm as starting, so a second press sends nothing. `arm.started`, `arm.failed`, `arm.stopped`, or a refusal clears the mark. When `session.changed` turns a failed arm to `running`, a prompt or another window started it, and the arm gets the mark too.
- **In a turn.** `arm.turn_started` sets `in_turn`. Your prompt in `arm.update` doesn't: it can wait in the pause queue, or behind the turn that runs now. `arm.turn_ended`, `arm.turn_failed`, `arm.failed`, and `arm.stopped` clear it. A turn that fails on a rate limit ends with the stop reason `queued`: it clears `in_turn` but adds no turn end to the transcript, so "Waits for the limit" shows.
- **Transcript.** `Transcript::apply(update)` parses one `SessionUpdate` with the pinned schema types. Agent text and thought chunks join the last entry of the same kind, unless their `messageId`s differ. Your prompts join only with the same `messageId`, so two prompts stay two entries. `tool_call` adds a `ToolEntry`, and `tool_call_update` changes it by `toolCallId`. `config_option_update`, `current_mode_update`, and `available_commands_update` add no entry: `arm.mode` and `arm.model` already carry what they mean. `usage_update` never reaches the app: `arm.usage` carries it. The plan updates add no entry: they are the agent's own to-do list, not tako's plan ([TDD 0014](0014-plan-compare.md#non-goals)). An update the app can't parse adds no entry, and goes to the log.
- **A tool entry** holds the title, kind, status, locations, and a short form of its content: text, a terminal ID, or "`src/sync/client.ts` +9 −2" for a diff. A `tool_call_update` that comes before its `tool_call` adds the entry, and the `tool_call` fills it in. The line counts leave out the lines the old and new text share at the start and the end. That's exact for one changed block, and counts too many for several. M3 brings real diffs.
- **A tool entry's title** shows no path twice. tako cuts the paths at its end that are also in its locations: "Read lib/net.ts" shows as "Read", then the link "lib/net.ts:6". A title with such a path in the middle stays whole, like "Move a.ts to b.ts".
- **Revisions.** Each entry keeps the revision of its last change. The view asks `changed_since(revision)` and measures only those rows again.
- **The schema crate.** The app depends on `agent-client-protocol-schema` 1.25.0 alone, with no default features, the version `agent-client-protocol` 5.9.0 pins in `Cargo.lock`. Not the whole `agent-client-protocol` crate, which brings its own runtime. A test checks that the two versions match.

### What `takod` adds

Small additions, so the view works when the app connects late. All follow [TDD 0002's rules](0002-takod.md#names).

| Change                              | What it adds                                                                                                                                                                                          |
| ----------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `session.get` and `session.changed` | `model`: the session's model setting. Each arm gets `mode` (the `arm.mode` payload), `model` (the `arm.model` payload), `paused` (`agent`, `until`), and `in_turn`                                    |
| `arm.history`                       | Your prompts, as `user_message_chunk` updates, in order. `arm.prompt` and `arm.start` also send one as `arm.update`, so every app sees it. For `arm.start`, it comes right after `arm.started`        |
| `arm.update`                        | No secrets. `takod` runs `tako-redact` on the text and the tool calls first. See [Redaction](#redaction)                                                                                              |
| `permission.asked`                  | `session`: the arm's session. `suggested`: the rules **Always allow** offers, like `["run(npm test *)"]`. `repo_folder`: the session folder for the Repo scope, or `null` when the repo isn't trusted |
| `permission.list`                   | `session` is optional. With no `session`, it lists the open prompts of every session                                                                                                                  |
| `agent.list`                        | `attach`: `true` when the profile has an `attach` command. `shown_name`: the agent's name to show                                                                                                     |
| `session.set_model`                 | New request: `session`, `model`, or `null` to clear it. Sets the session's model setting, any time. Arms that start after it use it. Running arms keep theirs. `session.changed` follows              |
| `repo.branch`                       | New request: `path`, a folder. Returns `branch`: the branch checked out there, or `null` when the folder is on no branch or in no repo. A missing folder gets `-32005`                                |
| `repo.list`                         | `last_used`: when you last used each folder. See [TDD 0013](0013-command-palette.md#takod)                                                                                                            |

`suggested` follows [TDD 0006's table](0006-gates.md#always-allow): one rule per action no rule allows yet. `takod` computes it with the same request reader and shell splitter the gate uses, so the app never parses a command. A command the splitter gives up on gets no rule. A path inside the arm's worktree or a session folder is relative to it.

#### Redaction

[ADR 0006](../adrs/0006-system.md) says tako removes secrets before it shows text. So `takod` runs `tako_redact::redact` on every `arm.update` before it sends it to the app:

- **What it redacts:** every text in the update except the ID and type fields: `sessionUpdate`, `toolCallId`, `kind`, and `status`. That covers the text of `user_message_chunk`, `agent_message_chunk`, and `agent_thought_chunk`, and each tool call's `title`, `rawInput`, `rawOutput`, `content`, and `_meta`.
- **Permission prompts too:** the tool call, the `suggested` rules, and the options in `permission.asked` and `permission.list` get the same redaction, so a `curl` command with a token never shows in a prompt. An option keeps its `optionId` and `kind`, so your answer still picks the right one.
- **Failures too:** the same redaction covers each error that carries an agent's or a program's own text:
    - `arm.failed` and `arm.turn_failed`: the `message` and the last stderr lines. The session file keeps the redacted text.
    - A mode change that fails: the `reason` in the `session.set_mode` reply and in `arm.mode`.
    - **Sign in again**: the agent's error in the `mcp_server.reconnect` reply.
    - **Add to an agent**: the last stderr line of the agent's command.
    - An adapter that doesn't install: the last lines of `curl` or `npm`, in the agent's `details` and the arm's stderr lines.
- **Redact, then cut:** `takod` redacts all the output it kept, then takes the last lines. So a limit can't cut a secret of several lines in two and show the rest.
- **Known values:** every value in the secret store, as for crash reports ([`crates/README.md`](../../crates/README.md#redaction)). `takod` reads them once and reads again after it sets or deletes a secret.
- **Once:** `takod` redacts an update before it sends it and keeps it in the arm's history, so `arm.history` returns the same text.
- **The app** gets each secret as `[REDACTED]`, and shows it as is.

### Interfaces

The `Takod` trait gets the M2 calls the view makes. `Client` already has most of them. `FakeTakod` gets each one. `set_reply(method, reply)` and `fail_with(method, error)` set what it answers, and `sent(method)` returns the params the app sent. With no reply set, it answers with an empty result, and `session.get` with `-32004`.

| Trait method        | Method                |
| ------------------- | --------------------- |
| `get_session`       | `session.get`         |
| `add_folder`        | `session.add_folder`  |
| `set_session_mode`  | `session.set_mode`    |
| `set_session_model` | `session.set_model`   |
| `stop_session`      | `session.stop`        |
| `change_plan`       | `task.change_plan`    |
| `start_task`        | `task.start`          |
| `close_compare`     | `task.close_compare`  |
| `list_agents`       | `agent.list`          |
| `repo_branch`       | `repo.branch`         |
| `start_arm`         | `arm.start`           |
| `prompt_arm`        | `arm.prompt`          |
| `cancel_arm`        | `arm.cancel`          |
| `stop_arm`          | `arm.stop`            |
| `start_arm_again`   | `arm.start_again`     |
| `arm_history`       | `arm.history`         |
| `list_permissions`  | `permission.list`     |
| `answer_permission` | `permission.answer`   |
| `add_rule`          | `permission_rule.add` |
| `ask_about_error`   | `error.ask`           |

The three `task.*` calls are for the plan view and the compare view ([TDD 0014](0014-plan-compare.md#interfaces)). The plan card uses the first two, and the compare card the third.

`list_permissions` takes `Option<&SessionId>`. `None` lists the open prompts of every session.

`Connection::note` handles `session.changed`, `task.changed`, `arm.started`, `arm.update`, `arm.turn_started`, `arm.turn_ended`, `arm.turn_failed`, `arm.failed`, `arm.waits`, `arm.paused`, `arm.resumed`, `arm.stopped`, `arm.mode`, `arm.model`, `permission.asked`, and `permission.closed`. Each one updates `LiveSessions`, then calls `cx.notify()` once. `session.state` updates the session's `state` and `waits_for` in the sidebar's list instead.

### The screen

It follows design screen 1, without the plan and the guess. [TDD 0014](0014-plan-compare.md#the-plan-view) adds the plan and the compare. The [right pane](0011-git.md#the-diff-tab) is next to the thread in every session. In a window under 1,180 px, the thread is the first tab:

```
┌ top bar ────────────────────────────────────────────────────────────────────┐
│ api-2   [AP api] [WE web] [+ Folder]           [Mode: Accept edits ⌄] [Stop all] │
├ transcript of the selected arm ─────────────────────────────────────────────┤
│                              [Add retry with backoff to the sync client.]   │
│ ✓ Read lib/net.ts                                                           │
│ I found withRetry() in lib/net.ts …                                         │
│ ┌ claude-code-1 (Claude Code) wants to run `pnpm test sync` ──────────────┐ │
│ │ [Allow once]  [Always allow]  [Deny]                                    │ │
│ └─────────────────────────────────────────────────────────────────────────┘ │
├ arms row ───────────────────────────────────────────────────────────────────┤
│ (● claude-code-1 AP Sonnet 5.5 · low · from the session)  (◌ codex-1 Paused)  (+ Arm) │
├ composer ───────────────────────────────────────────────────────────────────┤
│ Tell claude-code-1 something…                                               │
│ (Sonnet 5.5 · medium ⌄)                                                 (↑) │
└─────────────────────────────────────────────────────────────────────────────┘
```

A session with no arms shows screen 8's empty state instead of the thread: the logo, "What are we working on?", and the composer in the middle ([screen 122](../../design/previews/ship-a-feature/122-no-changes-yet.png)). [TDD 0009](0009-theme.md#the-plan-for-131) has the sizes and colors. When the session has a first message about an error, it shows screen 23 instead ([TDD 0010](0010-ask-an-agent.md#the-composer)).

- **Top bar.** The [session title](0005-agents.md#session-title), one folder chip per folder with a branch, **+ Folder**, the mode picker, **Stop all** while an arm works, the tokens used, and **Open in terminal**. **Go** shows until you start the plan ([TDD 0014](0014-plan-compare.md#the-plan-view)). **Open 3 PRs** shows once there's a change to open ([TDD 0011](0011-git.md#push-and-pull-requests)). The title and the empty space drag the window. The branch on a chip is the one of the arm you see, or of the newest arm with a worktree in that repo. With no such arm, it's the branch that's checked out in the folder. See [When the top bar runs out of room](#when-the-top-bar-runs-out-of-room).
- **The task.** A session with a task shows it first: your prompt, the loop line, and the plan card ([TDD 0014](0014-plan-compare.md#the-plan-view)). It comes before the transcript, and in place of the empty state.
- **The PR summary.** The last part of the thread, once no arm works and there's a change to open. The review card shows on top of the composer ([TDD 0011](0011-git.md#push-and-pull-requests)).
- **Arms row.** One arm chip per arm, in start order, right after the last message of the thread. It scrolls with the thread. It hides when the session has no arms. Click a chip to show its transcript. **+ Arm** points the composer at a new arm. While an arm waits to write, a gray line under the row says why ([TDD 0017](0017-no-repo.md#one-arm-writes-at-a-time)).
- **Arm chip.** A pill with the state dot, the arm's name, and its repo badge. The chip of an arm that waits to write says "Waits for writer-1". The chip of an arm in a loop says "No decisions" when its handoff has none ([TDD 0019](0019-arms-and-loops.md)). A chip with an open prompt gets a second dot, so you see that another arm needs you. The selected chip has an `active` border. The file and the context ring come with token use (#50).
- **Context card.** Opens under a chip when you hover it, or when you click it. It closes when the pointer leaves the chip and the card. It shows the arm's name, its model label, its state, the mode note, and **Cancel** during a turn, **Stop**, and **Attach**. Its rows on token use come from [TDD 0001](0001-token-use.md#ui).
- **Transcript.** A `MessageScroller` that follows the end while you're at the end, and stays put when you scroll up. Text renders as Markdown. Thoughts fold closed. A tool call is one line with its status icon, and opens to show its content.
- **Composer.** Sends to the selected arm with `arm.prompt`, or starts one with `arm.start`. Enter sends, and Shift+Enter adds a line. The round send button shows **Send** on hover. During a turn, it's off and the composer says "Press Esc to cancel the turn." Esc, or **Cancel** on the context card, calls `arm.cancel`. For a stopped or attached arm, the composer is off, with the reason. While a plan waits for you, it sends to the arm that wrote the plan, and ⌘↵ in an empty composer is **Go**. An error from `takod` shows under the composer, and your text stays.
- **Unsent text.** Each session keeps its own. Pick another session, and the composer shows that session's unsent text, or nothing. Sending clears it. The app keeps it in memory only, so it's gone when you close the window or quit.
- **Which arm.** The view shows the arm you picked. With none picked, it shows the first arm, or **+ Arm** when the session has none. After `arm.start`, it shows the new arm.
- **The agent for a new arm.** A new arm uses the agent of the session's model, which the [model picker](#model-label-and-picker) sets, then of your default model in `settings.yaml`, then the first agent in `agent.list` that can start an arm. One that [still needs its adapter](0005-agents.md#adapters) counts, so the pick stays the same before and after the fetch. The composer says which: "Starts a new Claude Code arm".

#### When the top bar runs out of room

The title, **Go**, and **Open 3 PRs** always show, and so does **Stop all** while an arm works ([screen 187](../../design/previews/ship-a-feature/187-top-bar-no-room.png)). The rest gets shorter, one step at a time, until the bar fits:

1. The branches leave the folder chips.
2. The tokens used go. In a window under 1,180 px, they never show.
3. A long title ends with "…", and keeps at least 160 px.
4. The folder names go, so each folder is a badge. In a window under 1,180 px, they never show.
5. "Mode: Accept edits" becomes "Accept edits", and **Open in terminal** loses its "⌘T".
6. **Open in terminal** becomes an icon.
7. The last folders fold into a count, like "+2". The first folder always stays.
8. The title gets the room that's left.

- **Point at** a cut title, a badge, the count, or the icon to read it in full.
- **Click the count** to see the folders that don't fit, each with its branch. A click on a row does nothing.
- **A branch** comes from `repo.branch`. The app reads it when you open the session, when you add the folder, and after a reconnect. So it can be old when you switch branches outside tako.

`session_header/fit.rs` picks the shape from the width of each part. It's a pure function.

### Links in messages

An arm writes its messages, so tako doesn't trust their links. One function, `markdown`, draws every message, and it holds the rule:

- **Only `https`, `http`, and `mailto` links open.** This covers a link in Markdown, a bare address, an `<a href>`, and an image with a link. A click on any other link does nothing, like `file:`, another app's address, or a path.
- **What opens is the [real address](0016-terminal.md#the-real-address),** from the same check as in the terminal: no user name before the site, and `xn--` names.
- **A click, a middle click, and the keyboard** open a link. A right click doesn't.

Hold the mouse over a link to see where it goes, before you click. The text of a link can say something else ([screen 126](../../design/previews/ship-a-feature/126-link-in-a-message.png)).

- **The box** is the terminal's [link box](0016-terminal.md#drawing). It shows the real address, and "Click opens it in your browser" or "Click opens it in your mail app". For any other link, it says "tako only opens web and mail links".
- **The address has only plain ASCII characters.** All others show as `%` codes, like `%E2%80%AE`, so an address can't change how it reads.
- **A long address** goes over more lines. If it still doesn't fit, the box shows the start, with the whole site name, and how many more characters there are.
- **The box opens next to the mouse and follows it.** It stays inside the window, and goes when you leave the link or scroll it away.
- **A link to a place in the same message,** like a footnote, has no box.

### Images in messages

Messages don't show images yet. In place of each image, `markdown` shows the broken-image icon and the image's description, the same as for a web image that can't load.

- **Every kind of image:** a web address, a `data:` image, a `file:` address, a path, an SVG, an `<img>`, and an image inside a link.
- **tako loads and decodes none of them.** It reads no file and sends no request for an image.
- **A link around an image** follows the rule in [Links in messages](#links-in-messages).

### Copy text

You can copy text from the thread, like in any Mac app.

- **Drag over the text** to select it, then press ⌘C. A double-click selects a word, and a triple-click a line. A drag can go over several replies.
- **What you can select:** an arm's replies, and the facts and the log of the [first message](0010-ask-an-agent.md#the-first-message). You can't select the log's title, like "Log (last 5 lines):", so ⌘C copies only the log's lines.
- **The highlight** is `ice_strong`, the color of selected text in the app ([TDD 0009](0009-theme.md#color-roles)). In a log, it's `log_selection`: the log's box is dark in both themes, so its highlight is too ([screen 163](../../design/previews/fix-an-error/163-selected-text-in-a-log.png)).
- **A drag stays in its place.** One that starts in the thread selects nothing outside it. One that starts outside, like in a terminal, selects nothing in the thread.
- **Text you select in the composer comes first.** ⌘C copies that instead.

gpui-base's `TextSelectionLayer` does the selecting. `Workspace` draws one, since tako doesn't use gpui-component's `Root` ([TDD 0009](0009-theme.md#context)).

### The New session page

The page shows when you press ⌘N, click **New session**, or start the app, and while a delete runs. It follows screens [8](../../design/previews/ship-a-feature/8-new-session.png) and [97](../../design/previews/ship-a-feature/97-deleting.png). Nothing is created until you send, so ⌘N leaves no empty session in the sidebar.

- **Top bar.** "New session", one folder chip per folder with its branch from `repo.branch`, and **+ Folder**, which adds a folder with macOS's folder picker.
- **Composer.** The text field, the model button, the folder chip, and the send button. The model button works like the one in a session, but the model you pick stays on the page until you send.
- **Folder chip.** "in: sync-service ⌄". It opens the menu of [screen 110](../../design/previews/ship-a-feature/110-folder-menu.png), with your repo folders and a check on each one in use. The folder you used last comes first. **No folder**, with "Just ask or learn", is always the first row. It takes every folder out ([screen 211](../../design/previews/ship-a-feature/211-no-folder.png)). **Find a folder…** filters the rows by name or repo ID. A click or Enter adds a folder or takes it out, and the menu stays open. **Choose another folder…** (⌘O) adds one with macOS's folder picker. Esc closes the menu. With every folder unchecked, **No folder** has the check.
- **The row you're on,** with the arrow keys or the mouse, has a 1.5 px border in `active`, the color of the focus ring ([screen 123](../../design/previews/ship-a-feature/123-folder-menu-row.png)). **Choose another folder…** gets it too. A checked row is gray, with a check and a bold name. A row can have both. The border takes no room, so the text never moves.
- **Next to each folder** in the menu is when you last used it: "today", "yesterday", "2 days ago", "last week", "3 weeks ago", "last month", and so on. Days are days on your calendar. Two folders with the same name show their paths instead. The dates come from `last_used` in [`repo.list`](0013-command-palette.md#takod). The app asks for it each time the page opens.
- **The dates can be a little old.** A prompt to a running arm doesn't change them.
- **The first folder** is the first one of the session you came from. With none, it's the newest session's, as in the [command palette](0013-command-palette.md#start-a-session-from-the-palette).
- **What you typed stays** when you look at another session and come back. So do the folders and the model you picked. Sending clears them. The app keeps them in memory only.
- **After you send,** the session opens with the [right pane](0011-git.md#the-diff-tab), so the composer moves to the left and gets narrower. The rest of the layout stays: 40 px between the title and the composer, and a `border_strong` border around it. Both use `new_session/layout.rs`. In a wide window, the composer also stays at the same height. In a smaller one, it moves down a little when the line under the title needs a second line, or when the tabs show over it.
- **With no folder,** the page says "This session has no folder. You can add one any time.", and the chip says **in: No folder**. Enter sends, and the session gets a [scratch folder](0017-no-repo.md#a-session-with-no-folder). Until `takod` answers with your sessions, the send button is gray, so tako never skips your last folder. The sidebar says "No sessions yet" until your first session.

When you send:

1. The app calls `session.open` with the folders, the model, and `new`. The send button is off until the reply, so a double Enter opens one session.
2. The app shows the new session and calls `arm.start` with your text and the agent you saw on the page.
3. If the session can't open, you stay on the page with your text and the error. If the arm can't start, your text waits in the new session's composer, with the error under it.

### Flow: start a session and its first arm

1. `tako ~/repos/api` opens the session. The app selects it (M1). You can also start one from the [New session page](#the-new-session-page).
2. The view calls `session.get` and `permission.list`, and draws the header. No arms yet: the transcript area shows "What are we working on?", like screen 8.
3. The model button shows the session's model, or your default from `settings.get`, marked "your default". You open it and pick Claude Code, then Sonnet. The app calls `session.set_model` for each pick.
4. You type a task and press Enter. The app calls `arm.start` with the session, the model's agent, and the prompt.
5. `arm.started`, then `arm.update` with your prompt, then `arm.turn_started`, `arm.mode`, and `arm.model` arrive. The transcript shows your prompt from that `arm.update`, so it shows once in every app. The context card shows "Sonnet 5.5 · medium · from the session" and the mode.
6. `arm.update` streams text and tool calls into the transcript. `arm.turn_ended` adds the stop reason, and the composer is free again.

### Flow: open a session the app didn't see start

1. You select the session. The view calls `session.get` and `permission.list` and draws the header and chips from them, with modes, models, and pauses.
2. Only for the selected arm, it calls `arm.history`. Until the reply comes, the transcript shows a loading line. Other arms load when you select them. This matches #117: no history loads for an arm you don't open.
3. `arm.update` and `arm.turn_ended` that arrive while `arm.history` loads wait in `waiting`, and apply after it. The reply can already hold some of them: the app skips the waiting updates that match the end of the reply, so none shows twice. A reply that comes after `arm.started` is dropped.
4. An arm whose history isn't loaded drops its `arm.update`s: `arm.history` brings them when you select it. `arm.started` starts the arm's transcript over, loaded and empty, since `takod` sends the arm's whole history right after it.

### Permission prompts

A prompt shows in its arm's transcript, at the end, on top of the composer, like design screens [37](../../design/previews/ship-a-feature/37-permission-prompt.png), [38](../../design/previews/ship-a-feature/38-always-allow.png), and [202](../../design/previews/ship-a-feature/202-permission-several-files.png). It stays there until `permission.closed`.

- **Card:** the prompt sits on top of the composer, joined to it, and shows only for the selected arm. A dot in `soon`, the title in `label`, the arm's mode on the right ("Ask mode"), the command or paths in a code box in `mono`, then "claude-code-1 waits until you answer." The arm's chip shows the same dot. The session's sidebar row shows it too, with "claude-code-1 asks to run a command" or "claude-code-1 asks to edit 3 files".

- **Title:** "claude-code-1 (Claude Code) wants to run", with `pnpm test sync` in the code box. The arm's name comes first, as the [design fixes](../../design/fixes.md) ask. The rest depends on the tool call's `kind`. `execute` shows `rawInput.command`, and `fetch` shows `rawInput.url`. `read`, `edit`, `delete`, and `move` show the paths in `locations`. Any other prompt shows "claude-code-1 (Claude Code) asks", with its `title` in the code box: `linear/create_issue`. The name in brackets is the agent's [shown name](../adrs/0003-agents.md#shown-name).
- **Several files:** the code box shows every path in `locations`, one per line. Each is relative to the worktree, and a path outside of it shows whole. A path listed twice shows and counts once. The title counts the files: "wants to edit 3 files". "wants to move files" has no count, since ACP doesn't say which path is the old one and which is the new one. One path has no count either: "wants to edit".
- **A long box scrolls,** with the paths of many files or a long command. It grows to 8 lines, and a line that wraps counts as the lines it takes. With more, it gets the [scroll bar](0009-theme.md#shared-parts), and the note starts with "Scroll to see all 14 files." or "Scroll to see all 23 lines." Tab and Shift-Tab reach the box, and the arrows, Page Up, Page Down, Space, Home, and End scroll it. In a small window the box gets shorter, down to 2 lines, so the buttons stay in view.
- **Hidden characters** show in the code box, like `<U+200B>`, the same way as in [the paste question](0016-terminal.md#security-and-privacy). Line breaks and tabs stay.
- **Buttons:** **Allow once**, **Always allow**, and **Deny**. **Allow once** sends the agent's `allow_once` option ID, picked by `kind`. **Deny** sends `reject_once`, or `reject_always` when the agent offers no `reject_once`. The agent's own `allow_always` and `reject_always` never show ([TDD 0006](0006-gates.md#always-allow)).
- **Always allow** opens an editor in the prompt, in place of the three buttons, like screen 38: one **Rule** field per rule in `suggested`, ready to edit, and **Save in** with **Global** or **Repo: sync-service**. With no `suggested` rule, it shows one empty field. Many fields scroll, so **Add and allow** stays in view. A rule with hidden characters shows them under its field: "This rule has hidden characters: run(npm<U+200B> test \*)". **Global** is picked first, with "Every repo, in ~/.tako". **Repo** shows "This repo only, in .tako", and shows only when `repo_folder` isn't `null`. **Cancel** closes the editor and sends nothing.
- **Add and allow** calls `permission_rule.add` for each rule, in order, then `permission.answer` with `allow_once`. An empty field gets "Write a rule, or cancel." and nothing is sent. A rule that doesn't parse gets `-32013`, and a Repo rule in a repo you don't trust gets `-32015`. The field shows the message, and the rules after it wait. The rules added before it stay added, and their fields lock, so the next **Add and allow** sends only the rest. Nothing reaches the agent until every rule is added.
- **No `allow_once` option:** **Allow once** and **Always allow** are off, with "Claude Code offers no one-time yes here".
- **After you answer,** the buttons are off until the reply. The prompt stays until `permission.closed`. Another error shows under the composer.
- **Closed elsewhere:** `permission.closed` from the gate, another app, or a stop removes the prompt. An answer that gets `-32004` removes it too.
- **The sidebar** groups sessions as Needs you, Running, and Done, like screen 1, from each session's `state` in `session.list`. `session.state` moves a session to another group, even one you haven't opened. An empty group doesn't show. See [TDD 0005](0005-agents.md#session-state).
- **The sidebar row's status line** shows the first of these: an open prompt, "Plan waiting for you" or "Compare ready · Writer on web" in blue, the state of a push like "3 PRs to approve", "claude-code-1 failed · 2 arms working" in red, "claude-code-1 starting · 2 arms working" in blue, "2 arms working" in blue, "PR summary to write" in blue, or "Merged · yesterday" in gray. A session you haven't opened shows only an open prompt, "Plan waiting for you", "Compare ready", or "Merged · yesterday", since `session.list` names no arm and no task.
- **The sidebar row's title** is the [session title](0005-agents.md#session-title), with hidden characters shown. A title that's cut shows in full when you point at it. **Search sessions** finds a session by its title and by its folder names.
- **Prompts from before the app connected:** the app calls `permission.list` once with no `session` after each `session.list`, when it starts and after a reconnect.

### Tab and the buttons

You can answer and press every button without the mouse ([screen 212](../../design/previews/ship-a-feature/212-buttons-and-tab.png), approved by @andresousadotpt on 2026-12-25).

- **Tab** goes to the next button, and **⇧Tab** goes back. Enter or Space presses it. Tab skips a gray button.
- **Tab also stops at each link in a message,** and Enter opens a web or mail link, as a click does. gpui-component 1.2.0 brings this, with a ring around the link, and tako can't turn it off. @andresousadotpt accepted the ring on 2026-12-29. When a link goes over more than one line, it's one stop, and only its part on the first line has the ring, except in the paragraphs below.
- **In a paragraph with inline code, a link over two lines is two stops.** The ring is around its part on the first line, and after the next Tab around its part on the second line. Enter opens the same link from both. gpui-base 1.2.0 does this, and @andresousadotpt accepted this case on 2026-12-29. The library does the same in a paragraph with an image, or with raised or lowered text (`<sup>`, `<sub>`). In all these paragraphs, a link over more lines has at least one stop for each line.
- **A button that opens a menu** also closes it: click it again, or go back to it with Tab and press Enter or Space.
- **The ring** shows only when you use the keyboard ([TDD 0009](0009-theme.md#shared-parts)).
- **A click keeps the focus where it was,** so you can go on typing.
- **A permission prompt never takes the focus while you type.** Tab from an empty message box goes to its first button that isn't gray. With text in the box, Tab indents. After you answer with the keyboard, the focus is back in the message box.
- **In a question, like Delete session,** Tab stays inside until you answer.
- **In a terminal and in the editor,** Tab does what it does there.
- **VoiceOver** says the name of each button, row, and text box, and follows the focus. macOS asks the view that has the keyboard what has the focus, and GPUI 0.3.0 gives its answer in the view around it. So tako makes the first view ask the second (`voiceover.rs` in `crates/platform`).

### Rename a session

Right-click a session in the sidebar and pick **Rename** ([screen 203](../../design/previews/ship-a-feature/203-rename-session.png)). It works while an arm does.

- **The field** opens over the title, with the whole title selected. Under it are the folders and the keys.
- **Enter** saves with `session.rename`. The title changes in the sidebar, the top bar, and the command palette.
- **Esc** closes the field and changes nothing.
- **An empty field** shows the title you get back in gray. When that's your prompt, the hint says "use your prompt".
- **A failed save** keeps the field open with your text: "tako couldn't save the title:" and the reason. Enter tries again.
- **A click elsewhere** closes the field when you changed nothing. A title you typed stays in the field until you press Enter or Esc.
- **When the session goes away,** the field does too.

### Mode picker

A `Select` in the header, with the five modes from strictest to most open. The selected value is the session's `mode` from `session.get`.

**Gray out** comes from one pure function, `header_modes(arms, agent)`. `agent` is the agent a new arm would use ([The screen](#the-screen)). Only arms that aren't stopped and have sent `arm.mode` count:

| Case                              | A mode is grayed out when                               | Reason shown                                    |
| --------------------------------- | ------------------------------------------------------- | ----------------------------------------------- |
| No arm yet                        | `agent` lists `modes` in `agent.list`, but not this one | "Claude Code doesn't offer the mode Read only." |
| One or more arms                  | Every arm's `arm.mode` lists it in `grayed_out`         | The first arm's reason                          |
| Some arms gray it out, some don't | Not grayed out. The option shows "codex-1 keeps Ask"    | Each arm that can't take it                     |
| Arms only read here               | Every mode but Read only                                | None on the option. The thread says why         |

- **Notes.** Each option shows its reason or notes after its name, on one line cut short to fit. The list draws every option at the same height.
- **Deny warning.** Auto review and Full access show the `deny_warning` of each arm that can take the mode, like "No deny rules reach Codex in this mode" ([TDD 0006](0006-gates.md#deny-hand-off)).
- **Pick a mode:** the app calls `session.set_mode`. The switch is off until the reply comes. Each arm's `outcome` shows on its context card: `set` as the new mode, `after_turn` as "Switches after this turn" until the turn ends, `not_offered` and `failed` with the reason, and `set_by_agent` as "Mode set by the agent". The outcomes stay until the next pick. An error, like `-32012`, keeps the old mode and shows the message next to the switch.
- **The arm's mode.** With no outcome to show, the context card shows the arm's mode from `arm.mode`. An arm whose `mode` is `null` shows "Mode set by the agent" ([TDD 0005](0005-agents.md#modes)).

### Model label and picker

**The label** on each context card comes from `arm.model`:

| `arm.model`                        | Label                                                                                                     |
| ---------------------------------- | --------------------------------------------------------------------------------------------------------- |
| `model`, `effort`, `from: session` | "Sonnet 5.5 · low · from the session"                                                                     |
| `from: you`                        | "Sonnet 5.5 · low · your default"                                                                         |
| `effort: null`                     | "Sonnet 5.5 · from the arm"                                                                               |
| `model: null`                      | "Model set by the agent"                                                                                  |
| `reason` set                       | The label, then the reason in its tooltip, like "Effort `max` isn't offered. Runs on the agent's default" |

`from` uses `ModelSource::name()` in [`model.rs`](../../crates/protocol/src/model.rs), so the words match the CLI and the error messages. The name is the one the agent reported in its model option, from `model_names` in `agent.list` ([TDD 0005](0005-agents.md#models)). A model with no reported name shows its ID: "sonnet · low · from the session". When a name arrives in `agent.changed`, the labels change. An arm that failed with `-32019` shows the error with the model's name, as [ADR 0016](../adrs/0016-model-settings.md) says.

**The picker** is the composer's model button, like screen 36. The button shows the session's model, like "Sonnet 5.5 · medium". With none, it shows your default from `settings.get`, like "Sonnet 5.5 · your default", or "The agent's default model". It stays on after arms start.

Its popover has three lists, and a pick calls `session.set_model` at once:

| List   | Rows                                                                                                  | A pick sends                  |
| ------ | ----------------------------------------------------------------------------------------------------- | ----------------------------- |
| Agent  | Every agent in `agent.list`. An agent that can't start an arm is grayed out, with its `reason`        | `agent` only                  |
| Model  | "The agent's default", the agent's `models`, then its `grayed_out_models`, grayed out with the reason | `agent` and `name`            |
| Effort | "The agent's default", then the agent's efforts for the picked model, as below                        | `agent`, `name`, and `effort` |

- **A long list scrolls.** Each list shows at most 254 px of rows, since some agents list dozens of models.
- **The picked row** has a check. With no model set, the agent is the one a new arm uses ([The screen](#the-screen)).
- **Running arms keep their model,** so their labels don't change. The popover says so: "New arms use this model. Running arms keep theirs."
- **Clear the session's model** shows when the session has one. It sends `null`, and new arms use your default again.
- **A fresh list.** The popover calls `agent.list` each time it opens, since an agent's models change after its first agent session.
- **During the call,** the rows are off. An error shows under the composer, and the button keeps the old model.

The effort row offers "The agent's default", then, without repeats:

1. The efforts `agent.list` lists for the agent and the picked model, in `efforts` ([TDD 0005](0005-agents.md#models)). So the row lists them before any arm in this session starts.
2. The efforts of this session's arms on the same agent and model.
3. The effort you picked.

The agent lists a model's efforts only after a model is set ([ADR 0016](../adrs/0016-model-settings.md)). Before that, item 1 comes from the profile's `efforts`. So a model `takod` hasn't run on yet and the profile doesn't list, and "The agent's default" model, get only items 2 and 3.

### Rate-limit pause

`arm.paused` sets the arm's state to paused: "Paused: Claude Code limit. Resumes at 14:00", in your local time. With `until: null`: "Paused: Claude Code limit. Tries again soon". `arm.resumed` clears it. A prompt you send to a paused arm shows in the transcript as "Waits for the limit" until its turn starts. The arm shows as in a turn only after `arm.turn_started`.

- **The context card** shows the paused text in place of "Working" or "Ready", and the chip's dot turns amber. "Failed", "Stopped", and the attached state win over it. "Ready" also shows for a stopped arm that still has its agent session, like after its CLI or after `takod` started again: your next message starts its agent.
- **Your local time:** `labels::paused` reads `until` with `jiff`, which GPUI already uses, and shows it in the system time zone. The `time` crate can't read the local offset in a program with several threads.
- **"Waits for the limit"** is a row after your prompt. It shows while the arm is paused and your prompt is the last entry. The agent's first update or `arm.resumed` removes it.

### Stop, cancel, and folders

- **Stop an arm:** **Stop** on its context card calls `arm.stop`. The card shows "Stopping…" until `arm.stopped`, then "Stopped". The transcript stays, read only.
- **Stop all:** calls `session.stop`. It asks first when an arm is in a turn: "Stop 3 arms? Their work so far stays in their worktrees." The number counts the arms that haven't stopped. Each running arm's context card shows "Stopping…" until its `arm.stopped`. The button shows only while an arm works: an arm is in a turn, or its CLI is open. To stop an idle arm, use its context card, or "Stop all arms in this session" in the command palette.
- **Cancel a turn:** Esc in the composer, or **Cancel** on the context card, calls `arm.cancel`.
- **Add a folder:** **+ Folder** opens the macOS folder picker (`prompt_for_paths`, folders only). The app calls `session.add_folder`. `session.changed` adds the badge. A repo that needs trust gets the trust prompt through `repo_trust.asked`, as today. If you cancel the picker, the app sends nothing.

### Attach

- **Attached state:** the chip of an arm whose `state` is `attached` says "in its CLI". Its card says "Open in Claude Code's CLI. When the CLI exits, the arm comes back to tako.", with **Show the terminal**. When the CLI runs in your own terminal app, the card says so and has no button. The composer is read-only, with "Exit the CLI to use this arm in tako". It keeps the text you typed before ([TDD 0016](0016-terminal.md#where-terminals-live)). `session.changed` brings the arm back when the CLI exits.
- **Attach** on the card, and **Open in terminal** ⌘T in the header, open one box. There you copy the `tako attach` command, or open the CLI in the **Terminal** tab ([TDD 0016](0016-terminal.md#open-in-terminal)).
- **Every arm that isn't attached shows Attach,** stopped arms too. When `agent.list` says the agent has no `attach`, the button is off, with "This agent can't open in a terminal".

### Errors

| What fails                                      | What you see                                                                                                                                                                                                                                                                                  |
| ----------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `arm.start` gets `-32009` Agent not ready       | Under the composer: the agent's `reason`, like "You have v0.162.1, and tako needs v0.178.0 or newer."                                                                                                                                                                                         |
| `arm.start` gets `-32019` Model not offered     | Under the composer, with the model's name. The prompt stays in the composer                                                                                                                                                                                                                   |
| `arm.failed`                                    | The chip turns red. The transcript ends with a red box: the message, the last stderr lines, **Start again**, and **Ask an agent** ([TDD 0010](0010-ask-an-agent.md)). When `arm.history` says `lost`, a gray line says why the transcript is empty. See [the screens](0005-agents.md#screens) |
| `arm.turn_failed`                               | A red box: "The turn failed.", the message, "claude-code-1 still runs. Write to it to go on.", and only **Ask an agent**. The chip is green, and the composer is free. The next turn clears it                                                                                                |
| `arm.turn_failed` with `-32034`                 | A red box with the message only, like "tako couldn't save a copy of course: No space left on device", and **Ask an agent**. When the turn didn't start, **Try again** too                                                                                                                     |
| `arm.start_again` is refused                    | Under the first error: "Can't start again." and the reason. The buttons stay. When the worktree is gone, its path shows and **Start again** goes away                                                                                                                                         |
| `arm.prompt` gets `-32010` Arm busy             | "Exit the CLI to use this arm in tako", or "Wait for the turn to end, or cancel it"                                                                                                                                                                                                           |
| `session.set_mode` gets `-32012`                | The switch keeps the old mode and shows "No arm in the session offers Full access" in the line under the header                                                                                                                                                                               |
| `session.set_model` fails                       | Under the composer. The model button keeps the old model                                                                                                                                                                                                                                      |
| `permission_rule.add` gets `-32013` or `-32015` | The rule field shows the message. The prompt stays open                                                                                                                                                                                                                                       |
| `session.add_folder` fails                      | A line under the header with the message                                                                                                                                                                                                                                                      |
| `session.rename` fails                          | Under the title's field, with the reason. The field keeps your text                                                                                                                                                                                                                           |
| `session.open` fails on the New session page    | Under the composer, with the folder and the reason, as in the command palette. Your text stays                                                                                                                                                                                                |
| `arm.stop` or `session.stop` fails              | A line under the header with the message. The chip goes back to its state                                                                                                                                                                                                                     |
| The link to `takod` drops                       | Today's banner. On reconnect, the view loads the session again, like a late app                                                                                                                                                                                                               |

## Options

| Option                                                                     | Verdict                                                                                                                                |
| -------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------- |
| **One transcript per arm, picked with its chip**                           | **Chosen.** With no planner yet, each arm is its own conversation. Matches the chips in screen 1                                       |
| One merged session transcript                                              | No: before loops, arms don't share one task. Their text would mix                                                                      |
| **`takod` adds the arm's state to `session.get`**                          | **Chosen.** One call gives a late app everything. The same shape comes in `session.changed`                                            |
| `takod` sends `arm.mode`, `arm.model`, and `arm.paused` again to a new app | No: the app can't tell when it has them all, and a session the app opens later still misses them                                       |
| **`takod` computes the suggested rule**                                    | **Chosen.** It has the profile's `requests` and the shell splitter. The app parses no command                                          |
| The app computes it                                                        | No: a second shell splitter, and the app would need each profile's `requests`                                                          |
| **The app reads `arm.update` with `agent-client-protocol-schema`**         | **Chosen.** [TDD 0005](0005-agents.md#interfaces) decided the app uses the schema types. The schema crate alone has no runtime         |
| The whole `agent-client-protocol` crate                                    | No: brings a runtime the app doesn't use `[AI INFERRED]`                                                                               |
| tako's own types for each update                                           | No: each new ACP update type would need app code first                                                                                 |
| **`session.set_model`, any time, for arms that start later**               | **Chosen.** The model stays a session level, as [ADR 0016](../adrs/0016-model-settings.md) says, and the label says "from the session" |
| `session.set_model` before the first arm only                              | No: to try another model, you'd need a new session                                                                                     |
| Send the picked model on every `arm.start`                                 | No: the label would say "from the arm", and a restored arm would lose the session level                                                |
| **Attach: copy `tako attach` in M2, a box with both in M3**                | **Chosen.** Worked before the app had terminals                                                                                        |
| Open Terminal.app with the command                                         | No: needs Apple Events and your terminal of choice. The pane comes in M3                                                               |
| Wait for the terminal pane                                                 | No: #24 would wait for M3                                                                                                              |

## Checks

- **Speed:**
    - Selecting a session makes two calls, `session.get` and `permission.list`, and draws from them. Listing the sessions adds one `permission.list` with no `session`, after the first frame. `arm.history` loads after the first frame, for one arm only. Start's "loads the last session" stays inside 300 ms.
    - `takod` sends text at most every 50 ms per arm ([TDD 0005](0005-agents.md#interfaces)). The app parses Markdown again only for the entry that changed. Earlier entries keep their parsed form.
    - `MessageScroller` draws only the visible rows, so a long transcript scrolls at 120 fps `[AI INFERRED]`. The release check scrolls a 10,000-entry transcript.
    - Typing in the composer touches no `takod` call, so key to screen stays under 16 ms.
    - Redaction adds work to each `arm.update` in `takod`. `make check-speed` gets a redaction measure: the median time to redact one 16 KB tool call output with 20 values in the secret store. It took 0.24 ms on an Apple M4 Pro. The limit is < 2 ms, so a slower CI runner still passes, and it stays far inside the 50 ms batch.
- **Security and privacy:**
    - The app shows what the agent sent, minus secrets: `takod` [redacts](#redaction) it first. A secret split across two updates can pass, since each update is checked alone. So can one that the 64 KB stderr limit cuts, when the last 20 lines hold all 64 KB.
    - The session view writes no file. Rules go through `permission_rule.add`, so `takod` keeps the trust record right ([TDD 0006](0006-gates.md#always-allow)).
    - Nothing new leaves your Mac.
    - A link in a message can open only a web or mail address. See [Links in messages](#links-in-messages).
    - Messages don't show images yet. See [Images in messages](#images-in-messages).
- **Tests:**
    - **Unit, transcript:** each update type, chunks that join, a `tool_call_update` before its `tool_call`, an update that doesn't parse, and a history with your prompts.
    - **Unit, labels and gray-out:** each row of the label table, a model with and without a reported name, the model picker's rows, the paused text with and without `until`, and each `header_modes` case.
    - **Unit, live sessions:** notifications that arrive while `arm.history` loads apply once, in order.
    - **UI, with `FakeTakod`:** select a session and see its chips. Push `arm.update` and see the text. Push `permission.asked`, click **Allow once**, and check the `permission.answer` call and its option ID. **Always allow** with an edited rule sends `permission_rule.add`, then `permission.answer`. Pick a mode and check `session.set_mode`. Pick an agent, a model, and an effort, before and after arms start, and check `session.set_model`. **Clear the session's model** sends `null`. Push `arm.paused`, then `arm.resumed`. Hovering or clicking a chip opens its context card. **Stop** sends `arm.stop`, and the card shows "Stopped" after `arm.stopped`. **Stop all** asks first during a turn, then sends `session.stop`. **+ Folder** sends `session.add_folder` with the picked folder, and a canceled pick sends nothing. GPUI's test platform answers `prompt_for_paths`, so no folder picker opens. An attached arm turns the composer off, and **Attach** copies the command. Type in one session, pick another, and check that its composer is empty, that Enter sends only the shown session's text, and that the first text is back when you return.
    - **UI, links in messages:** web and mail links open at their real address, with a click, a middle click, and the keyboard. No other link opens. Text in the message card has no links.
    - **UI, images in messages:** no kind of image is loaded or decoded, in the transcript, the message card, or its log. Each one takes the same space as a web image that can't load.
    - **UI, copy text:** a drag over a reply, over a part of one, over two replies, over the facts of a first message, and from the facts into the log, then ⌘C, copies exactly that text. The log keeps its empty lines and its spaces, and its title is never copied. A click ends the selection. A drag from outside the thread selects nothing in it. Selected text in the composer comes first.
    - **UI, New session page:** send, and check `session.open` and `arm.start`. The composer keeps its height and its gap to the title, and in a wide window it moves only to the side. Press Enter twice, and one session opens. Make each call fail, and your text stays. Check and uncheck folders with the menu, the keyboard, and macOS's picker. The border follows the arrow keys and the mouse, and a checked row stays checked. Check the dates, and the paths of two folders with the same name. Look at another session, and your text is still there. With no folder, type, press Enter, and `session.open` gets no folders.
    - **UI, rename:** Enter, Esc, an empty field, a title that stays the same, a failed save, a click elsewhere, a session that goes away, and a rename while an arm works. The search finds a session by its title and by its folder.
    - **Socket:** each `takod` addition, with the fake agent: `session.get` with mode, model, and pause, prompts in `arm.history`, `session` in `permission.asked`, `permission.list` with no `session`, `suggested` for a compound command, `repo.branch` on a branch, on none, and for a missing folder, `session.set_model` before and after the first arm: a running arm keeps its model, and the next arm gets the new one. A sample token and a value from the secret store, in a fake agent's text, tool call, and permission prompt, reach the app as `[REDACTED]`, in `arm.update`, `arm.history`, `permission.asked`, and `permission.list`. The same two in a fake agent's error and stderr reach the app as `[REDACTED]` in `arm.failed`, and so they do in a refused mode change, a failed reconnect, a failed `mcp_add`, and a failed adapter install. A stored value of two lines that the 20-line limit cuts stays hidden.
    - **Real Mac:** one session with a Claude Code arm and a Codex arm. Both stream, a prompt gets **Always allow**, the mode changes, and `tako attach` from the copied command opens the arm.

## Plan

Each step ships on its own and leaves tako working. The last column says which issue's app part the step lets close.

| Step | What ships                                                                                                                                                                                                                                                                          | Issue    |
| ---- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------- |
| 1    | **`takod` additions.** Arm state in `session.get`, prompts in `arm.history`, `suggested` and `repo_folder` in `permission.asked`, `attach` in `agent.list`, `session.set_model`. Socket tests                                                                                       | None     |
| 2    | **Redaction.** `takod` runs `tako-redact` on each `arm.update` and each permission prompt's tool call before it sends or keeps them. The redaction measure in `make check-speed`, the [speed budget](../adrs/README.md#speed-budget), and [TDD 0004's speed step](0004-tests.md#ci) | None     |
| 3    | **Trait and fake.** The M2 calls on `Takod` and `FakeTakod`. The schema crate in the app. `LiveSessions` and `Transcript`, with unit tests. Nothing on screen yet                                                                                                                   | None     |
| 4    | **Session view.** The header, chips, and transcript from `session.get`, `arm.history`, and `arm.update`. The composer with `arm.start`, `arm.prompt`, and `arm.cancel`                                                                                                              | #22      |
| 5    | **Permission prompts.** **Allow once** and **Deny**, `permission.list` on select, `permission.closed`, and the sidebar mark. `session` in `permission.asked`, and `permission.list` with no `session`                                                                               | #22      |
| 6    | **Rate-limit pause.** The paused text on the chip, and "Waits for the limit" in the transcript. #22 closes after a real-Mac run                                                                                                                                                     | #22      |
| 7    | **Always allow.** The rule editor with `suggested`, **Global** or **Repo**, and the error on a bad rule                                                                                                                                                                             | #27      |
| 8    | **Mode picker.** The header `Select`, gray-out, the deny warning, and each arm's outcome on its chip. #27's other open parts, like `tako check` for rules, stay on #27                                                                                                              | #26, #27 |
| 9    | **Model label and picker.** The label on each chip, and the composer's model button with `session.set_model`, before and after arms start. The loop levels stay on #31 for M4                                                                                                       | #31      |
| 10   | **Stop and folders.** **Stop**, **Stop all**, and **+ Folder**                                                                                                                                                                                                                      | #23      |
| 11   | **Attach.** The attached state, and **Attach**, which copied `tako attach`. The box of [TDD 0016](0016-terminal.md#open-in-terminal) took its place                                                                                                                                 | #24      |
| 12   | **New session page.** The top bar, the composer with the folder chip and its menu, and `repo.branch`                                                                                                                                                                                | #171     |
| 13   | **Session titles.** The title from your prompt or an error, `session.rename`, and **Rename** in the sidebar                                                                                                                                                                         | #169     |

## Open

- **Three parts of [screen 126](../../design/previews/ship-a-feature/126-link-in-a-message.png) wait for `gpui-component`.** Version 1.2.0 still lacks what they need (#172):
    - **A link tako won't open** is blue with a solid line, not in the text color with a dotted one. The library can color a single link now, but GPUI 0.3.0 can't draw a dotted underline.
    - **The box with the address** is next to the mouse, not 6 px under the link. `link_tooltip` and the new `on_link_hover` give the address, but not the place of the link.
    - **A link around an image** has no box. Both work only for links in text.
- **Tab doesn't scroll to a link.** In a long message, the link that has the focus can be out of view, so you don't see its ring. gpui-base 1.2.0 doesn't scroll to it, and it doesn't tell tako which link has the focus.
- **Arms by hand.** **+ Arm** and the agent from the model button are how you start arms before M4. Does **+ Arm** stay once loops pick the arms?

What @andresousadotpt decided on 2026-12-21:

- **An agent has a shown name,** in its [profile](../adrs/0003-agents.md#shown-name). The session view says "Claude Code", not `claude-code`. A profile without one shows its ID.

What @andresousadotpt decided on 2026-12-22:

- **Screen [110](../../design/previews/ship-a-feature/110-folder-menu.png) is approved.** Screen 211 replaced 109 on 2026-12-25 ([TDD 0017](0017-no-repo.md#open)).
- **The folder menu checks several folders,** and stays open while you do. You can uncheck every folder until the first arm starts. After that, you can only add folders.
- **Each folder in the menu shows when you last used it,** like "2 days ago". Two folders with the same name show their paths instead. The other texts, like "yesterday", "3 weeks ago", and "last month", are approved too. The date can be a little old, because a prompt to a running arm doesn't change it.
- **A blue border marks the row you're on** in the folder menu, with the arrow keys or the mouse. A checked row stays gray, and a row can have both ([screen 123](../../design/previews/ship-a-feature/123-folder-menu-row.png)).
- **A session with no arms looks like the New session page.** Its right pane shows too, so the composer moves to the left after you send ([screen 122](../../design/previews/ship-a-feature/122-no-changes-yet.png)).
- **The line under the title** is "This session opens in sync-service. Add more folders in the top bar."
- **"Starts a new Claude Code arm" stays** next to the chips, though screen 8 doesn't draw it.
- **Starting again between turns, and an empty transcript after a restart:** the texts are in [TDD 0005](0005-agents.md#decided).

What @andresousadotpt decided on 2026-12-23:

- **You can select text in the log** of a first message. Its highlight is always the dark theme's, in light too, because `ice_strong` in light hides `log_text`: the contrast is 1.03:1. [Screen 163](../../design/previews/fix-an-error/163-selected-text-in-a-log.png) is approved.
- **You can't select the log's title.**
- **The top bar gives way in the order above,** and **Stop all** shows only while an arm works ([screen 187](../../design/previews/ship-a-feature/187-top-bar-no-room.png)).

What @andresousadotpt decided on 2026-12-24:

- **A permission prompt shows every path,** and a box with more than 8 lines scrolls. [Screen 202](../../design/previews/ship-a-feature/202-permission-several-files.png) is approved. Many rules under **Always allow** scroll too. That has no drawing, and stays as built.
- **Words in Persian and Indian languages can get marks for hidden characters,** and so can the flags of England, Scotland, and Wales.

## Sources

Read on 2026-12-20.

- `agent-client-protocol-schema` 1.25.0, `src/v1/client.rs` (`SessionUpdate`, `PermissionOptionKind`) and `src/v1/tool_call.rs` (`ToolCall`, `ToolCallStatus`, `ToolCallContent`): https://docs.rs/agent-client-protocol-schema/1.25.0
- gpui-component 1.0.0, `src/message_scroller.rs`, `src/select.rs`, `src/popover.rs`, `src/hover_card.rs`, `src/text/mod.rs`: https://crates.io/crates/gpui-component/1.0.0
- gpui-base 1.0.0, `text::markdown`: https://crates.io/crates/gpui-base/1.0.0
- gpui-base 1.2.0, `src/text/`, read on 2026-12-28: https://github.com/longbridge/gpui-kit/tree/v1.2.0/crates/base/src/text
- GPUI 0.3.0, `App::prompt_for_paths` in `src/app.rs`, and `FollowMode::Tail` in `src/elements/list.rs`: https://crates.io/crates/gpui/0.3.0
- The app and protocol code at commit `26d512d`: [`crates/app/src`](../../crates/app/src), [`crates/protocol/src`](../../crates/protocol/src)
- Issues #22, #23, #24, #26, #27, #30, #31, #117, and their comments
