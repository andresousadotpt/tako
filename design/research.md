# Research

What other products do, what we take from it, and the ideas it led to. The main risk drives every choice: **friction kills adoption**.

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
| 6–8 px status dots, one accent colour, 1 px borders, almost no shadows               | vibe-kanban, Superset, Crystal                                                                                                                             | Keep the UI quiet. The arms are the only thing that moves.                                      |
| Failed is a triangle, not only a red dot                                             | [Warp](https://docs.warp.dev/agents/using-agents/managing-agents)                                                                                          | Shape tells the state, so colour is never the only signal.                                      |
| Notify only when the agent isn't visible                                             | [Zed](https://zed.dev/docs/ai/agent-panel)                                                                                                                 | The menu bar item takes over when tako is in the background.                                    |
| Diff review with files left, "0/4 · 491 lines left", mark as viewed                  | [Devin review](https://mobbin.com/screens/81191074-0be6-4523-8cb0-10f8e48918e2), [Replit](https://mobbin.com/screens/e92dd0ec-6660-4610-930a-38900c351734) | Review progress is a natural place for one inline question.                                     |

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
2. **See every arm in one second.** A pulse strip in the title bar (one capsule per task, one glyph per arm) and a "needs you" queue, one key per answer. Permission prompts go in the same queue. A menu bar item shows the same when tako is in the background. Six arm states, each with its own shape.
3. **Compare is a glance.** One row in the timeline. Right: a check. A miss: "surprise saved", reason first. `Space` opens the side-by-side view.
4. **First run, zero setup, no gate.** `tako` opens the whole app on your repo. It reuses your Claude Code login and skills, and says what it found in a small notice. The brain map starts in fog. A skippable tour runs on top of the real UI, with a checklist you can reopen.
5. **Show the cost.** The status bar splits learning time from blocking time. One dial: Learn, Balanced, Ship. A weekly recap with real numbers and no streaks.

## Other ideas from the brainstorm

Not mocked up yet:

- **Start only the arms the task needs.** A small change gets the Reader and the Writer. Show the token cost.
- **A worktree per task**, so arms never touch your working tree.
- **Open in terminal** (`⌘T`): the same session in plain Claude Code. No lock-in.
- **Never hide the diff.** Peeking counts as a skip, nothing more.
- **Hook-only mode:** tako as a Claude Code hook plus a menu bar item, no app. The cheapest way to try it.
- **Point at the hidden line:** click the line where you think the change lands.
- **PR receipt** (opt-in): "Author predicted 4 of 5 touched files."
- **Remove the loop stepper and the "high stakes" tags** from the main screen. Say it only when it changes what happens: "Touches payments. One question before merge."
