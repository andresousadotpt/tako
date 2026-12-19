# Research

What other products do, what we take from it, and the ideas it led to. The main risk drives every choice: **if tako adds friction, people stop using it**.

The mockups are in [mockups.figcraft](mockups.figcraft). See the [design README](README.md).

## What we learned

### Agent workspaces

| Pattern                                                                              | Seen in                                                                                                                                                    | What we take                                                                                    |
| ------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------- |
| Agent asks a question in a card above the prompt box, with numbered options and keys | [Claude](https://mobbin.com/screens/34aa9592-2138-4be6-95f6-4aa7410e9bb9), [Unify](https://mobbin.com/screens/ca1f0060-e1ab-4ba2-98f9-6a9789f2afc4)        | The prediction goes there too. You pick, you don't type.                                        |
| One row per session, with a status line ("PR is ready · +395 −96")                   | [Devin](https://mobbin.com/screens/60fffda0-a851-467d-8f72-1173012b320d), [GitHub agents](https://mobbin.com/screens/4c6b8430-91b8-44c5-af53-4ea8da214d35) | The sidebar lists tasks, not arms.                                                              |
| Tool calls grouped and folded ("4 actions")                                          | [Replit](https://mobbin.com/screens/20a3ac62-d3ef-4bd1-9feb-235af79faa5c)                                                                                  | One line per arm. Details on demand.                                                            |
| A plan with a progress bar and time left ("Step 1 of 7 · 3 min left")                | [Rox](https://mobbin.com/screens/107c729c-a68d-48e3-8ece-51d43eff4215), [Lindy](https://mobbin.com/screens/9f4affd5-f387-4149-860e-95c83f9bbba5)           | A one-line narrator under the task title.                                                       |
| Agents on a radial map around a hub                                                  | [Cofounder](https://mobbin.com/screens/a7d0fb08-5732-4c70-8f1a-0921503eb800)                                                                               | Good for the brand (an octopus), not for daily use. Keep it for the Dock icon and empty states. |
| Only "needs input" and "failed" pulse; normal work is still                          | [Superset](https://github.com/superset-sh/superset)                                                                                                        | Calm while working, loud only when you're needed.                                               |
| 6–8 px status dots, one accent color, 1 px borders, almost no shadows                | vibe-kanban, Superset, Crystal                                                                                                                             | Keep the UI quiet. The arms are the only thing that moves.                                      |
| Failed is a triangle, not only a red dot                                             | [Warp](https://docs.warp.dev/agents/using-agents/managing-agents)                                                                                          | Shape tells the state, so color is never the only signal.                                       |
| Notify only when the agent isn't visible                                             | [Zed](https://zed.dev/docs/ai/agent-panel)                                                                                                                 | The menu bar item takes over when tako is in the background.                                    |
| Diff review with files left, "0/4 · 491 lines left", mark as viewed                  | [Devin review](https://mobbin.com/screens/81191074-0be6-4523-8cb0-10f8e48918e2), [Replit](https://mobbin.com/screens/e92dd0ec-6660-4610-930a-38900c351734) | Review progress is a natural place for one inline question.                                     |

### Tokens and the context window

Where agent tools show tokens used and how full the context is. Read on 2026-12-18.

| Tool                                                                                                              | Where it shows                                                 | Format                                                                                                                                                                  | Near the limit                                                                                                                                  |
| ----------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------- |
| [Claude Code](https://code.claude.com/docs/en/commands)                                                           | The `/context` and `/usage` commands. A statusline you script  | A colored grid (`/context`). Tokens per model (`/usage`). The [statusline](https://code.claude.com/docs/en/statusline) gets `used_percentage` and `context_window_size` | Compacts on its own. With that off: "Context limit reached · /compact or /clear to continue" ([errors](https://code.claude.com/docs/en/errors)) |
| [Codex CLI](https://learn.chatgpt.com/docs/codex/cli)                                                             | The footer under the prompt, and `/status`                     | "100% context left"                                                                                                                                                     | `/compact` by hand. Auto-compact isn't in the docs `[AI INFERRED]`                                                                              |
| [Zed](https://zed.dev/docs/ai/agent-panel)                                                                        | The agent panel, next to the profile picker in the message box | A token count for the thread. The docs don't show the format                                                                                                            | Compacts at a set threshold and adds a "Context Compacted" entry. A small window gets a banner: Start New Thread or New From Summary            |
| Cursor ([staff reply on the forum](https://forum.cursor.com/t/where-did-context-window-fill-indicator-go/156687)) | In the chat, and on hover over the chat title                  | A ring. The percentage shows only on hover. A breakdown by category                                                                                                     | Not documented. Not a primary source `[AI INFERRED]`                                                                                            |
| [Cline](https://cline.bot/blog/understanding-the-new-context-window-progress-bar-in-cline)                        | The task header                                                | A bar against the model's window, plus ↑ input and ↓ output tokens. Details on hover since [v3.31](https://cline.bot/blog/cline-v3-31)                                  | Compresses old context. Auto-compact is optional. Suggests a new task at 70–80%                                                                 |
| [Warp](https://docs.warp.dev/agents/local-agents/interacting-with-agents/)                                        | Each conversation                                              | Hidden under 20%, then a bar. A usage card with View breakdown                                                                                                          | The bar turns red. Summarizes on its own past the limit                                                                                         |
| [Gemini CLI](https://geminicli.com/docs/cli/settings/)                                                            | The footer, hidden by default                                  | "% context left"                                                                                                                                                        | Not in the docs                                                                                                                                 |
| Amp ([Handoff](https://ampcode.com/news/handoff))                                                                 | No indicator now `[AI INFERRED]`                               | None                                                                                                                                                                    | Hand off to a new thread instead of compacting. The [plugin API](https://ampcode.com/docs/plugin-api) compacts at 90%                           |

tako gets the numbers from ACP's `usage_update`: `used` (tokens in context), `size` (the context window), and an optional `cost`. It has been stable since June 2026 ([schema](https://agentclientprotocol.com/protocol/schema), [RFD updates](https://agentclientprotocol.com/rfds/updates)). Tokens used per turn or per session are still a draft ([token usage RFD](https://agentclientprotocol.com/rfds/token-usage)).

What we take:

- **A ring at a glance, numbers on hover.** Like Cursor. A running arm's chip has a small context ring. Hover or click it for the context card: "84k / 200k", a bar, and the tokens the arm used.
- **Per arm, not per chat.** Each arm is its own agent session with its own context, so the meter goes on the arm chip. The session total ("412k tokens used") sits in the top bar, like Cline's task header.
- **Amber near the limit.** At 80% the ring and the card turn amber, and the card says the agent may compact soon. The agent compacts, not tako. The 80% comes from Cline's 70–80% advice `[AI INFERRED]`.
- **No money, no estimate.** tako shows only what the agent reports, and never `cost`.
- **Tokens used come from one unstable feature.** tako turns on ACP's `unstable_end_turn_token_usage` and adds up each turn's `usage` ([TDD 0001](../docs/tdds/0001-token-use.md)). An agent that doesn't send it shows the context only.

### Learning apps

| Pattern                                                                | Seen in                                                                                                                                                                                                                             | What we take                                                 |
| ---------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------ |
| "Your answer" and "Correct answer" stacked, then the explanation       | [Codecademy](https://mobbin.com/screens/f3bd03d2-37ca-4c3c-bf0e-b2a307559fd2)                                                                                                                                                       | Compare shows both side by side, but the reason comes first. |
| Feedback in a bottom tray; numbered options with key hints             | [Uxcel](https://mobbin.com/screens/fea48598-872d-48de-be75-89b104adfc06), [Duolingo](https://mobbin.com/screens/a8836fb1-fcfc-4657-8cbf-775a3facb219), [Brilliant](https://mobbin.com/screens/53d96faf-91a1-4af0-a917-53dc15960836) | Keys 1–4, Enter, Esc everywhere.                             |
| "Press Space to flip, ←/→ to navigate"                                 | [Gemini Notebook](https://mobbin.com/screens/f4b71689-ff65-41bc-acf1-6944ee74f380)                                                                                                                                                  | Flash rounds work with the keyboard only.                    |
| Misses don't count against you unless you give up                      | [Execute Program](https://notes.andymatuschak.org/Execute_Program)                                                                                                                                                                  | A miss is a "surprise", never a fail.                        |
| Grades that describe the experience ("Forgot", "Recalled with effort") | RemNote                                                                                                                                                                                                                             | Use plain labels, not scores.                                |

### What to avoid

- **Streak guilt** (Duolingo): no streaks.
- **A growing due pile** (Anki): never show a total. Show "3 for this wait".
- **Quizzes that block the work** (Coursera): the only gate is the one-line explain-back before a high-stakes merge.
- **Red for a wrong guess**: it reads as failure. Use ice blue and "surprise saved". Keep red for broken code.

## The ideas

1. **The guess lives where you type.** The prediction docks above the prompt box. Options come from the plan. One key answers: `1`–`4` picks, then you say how sure you are (guessing, fairly sure, or certain). `Esc` is a gap. No visible countdown.
2. **See every arm in one second.** A pulse strip sits in the title bar: one capsule per task, one glyph per arm. A "needs you" queue takes one key per answer. Permission prompts go in the same queue. A menu bar item shows the same when tako is in the background. Six arm states, each with its own shape.
3. **Compare is a glance.** One row in the timeline. Right: a check. A miss: "surprise saved", reason first. `Space` opens the side-by-side view.
4. **First run, zero setup, no gate.** `tako` opens the whole app on your repo. It finds your agents, their logins, and your skills, and says what it found in a small notice. The brain map starts in fog. A skippable tour runs on top of the real UI, with a checklist you can reopen.
5. **Show the cost.** The status bar splits learning time from blocking time. The learning dial: Learn, Balanced, Ship. A weekly recap with real numbers and no streaks.
6. **Every arm shows its model and its context.** Each arm says what it runs on and where that came from: "Sonnet 5.5 · low · from the arm". You set one default in Settings; an arm, a loop, or a session can set its own. A running arm's chip has a context ring, and hover shows "84k / 200k".

## Other ideas from the brainstorm

Not mocked up yet:

- **Start only the arms the task needs.** A small change gets the Reader and the Writer. Show the tokens it used.
- **A worktree per task**, so arms never touch your working tree.
- **Open in terminal** (`⌘T`): the same session in the agent's own CLI. No lock-in.
- **Hide the diff only when you learn.** If the dose grid asks for a prediction, the diff stays hidden until you guess. If not, you see it right away. Peeking counts as a skip, nothing more.
- **Hook-only mode**: tako as a hook in your agent plus a menu bar item, no app. The cheapest way to try it.
- **Point at the hidden line**: click the line where you think the change lands.
- **PR receipt** (opt-in): "Author predicted 4 of 5 touched files."
- **Remove the loop stepper and the "high stakes" tags** from the main screen. Say it only when it changes what happens: "Touches payments. One question before merge."
