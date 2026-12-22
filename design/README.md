# Design

tako's mockups. Open [mockups.figcraft](mockups.figcraft) in FigCraft.

> Draft. The base looks like tools you already use. Only the parts that are new to tako look new.

To do after the ADRs, and the drawings that wait for approval: [fixes.md](fixes.md).

## The idea

- **Familiar shell.** Sessions on the left, the thread in the middle, the diff on the right. Like Cursor, Codex, or Devin. Neutral greys, one blue for tako.
- **New where tako is new.** Predict, compare, and the brain map get their own look. Everything else stays out of the way.
- **Global or repo.** Every skill, arm, loop, and bot is yours (in `~/.tako`) or the repo's (shared and committed). Yours show "(global)".
- **No projects.** A session works in one or more folders. Each repo has a small color badge (`SY`, `WE`, `AP`), so you always see which repo an arm works in.
- **No gate on first run.** You get the whole app at once. The tour runs on top of it, and you can skip it.
- **Every error has Ask an agent.** It opens a session with the first message already written.

## Journeys

The file has one page per journey. On each page, the screens go left to right in the order you meet them. Edge cases (empty, error, at scale) sit in a row below. A screen can show up on more than one page.

| Page                             | Screens                                                                          | Previews                                                          |
| -------------------------------- | -------------------------------------------------------------------------------- | ----------------------------------------------------------------- |
| 0 Shared                         | Sidebar, colors, patterns                                                        | [shared](previews/shared/README.md)                               |
| 1 Onboarding                     | 21, 25, 26; below: 27                                                            | [onboarding](previews/onboarding/README.md)                       |
| 2 Ship a feature across repos    | 8, 36, 10, 1, 37, 38, 2, 11, 12; below: 50–67, 85–87, 95–107, 109, 110, 122, 123 | [ship-a-feature](previews/ship-a-feature/README.md)               |
| 3 Fix an error                   | 22, 23, 18; below: 39, 40, 42, 80–84, 108                                        | [fix-an-error](previews/fix-an-error/README.md)                   |
| 4 Learn a new codebase           | 4, 3                                                                             | [learn-a-new-codebase](previews/learn-a-new-codebase/README.md)   |
| 5 Practice and learning sessions | 16, 17                                                                           | [practice-and-learning](previews/practice-and-learning/README.md) |
| 6 Build your own                 | 13, 14                                                                           | [build-your-own](previews/build-your-own/README.md)               |
| 7 Delegate to a bot              | 7, 15, 22, 5                                                                     | [delegate-to-a-bot](previews/delegate-to-a-bot/README.md)         |
| 8 Notes                          | 19                                                                               | [notes](previews/notes/README.md)                                 |
| 9 Repos and settings             | 9, 28, 29, 35, 30–32, 24, 33, 34; below: 92                                      | [repos-and-settings](previews/repos-and-settings/README.md)       |
| 10 Progress                      | 20                                                                               | [progress](previews/progress/README.md)                           |
| 11 Scale                         | 6, 3, 9; below: 43–49, 93, 94, 111                                               | [scale](previews/scale/README.md)                                 |
| 12 Terminal                      | 68–74                                                                            | [terminal](previews/terminal/README.md)                           |
| 13 Editor                        | 75–79, 88–91, 112–121                                                            | [editor](previews/editor/README.md)                               |

## Screens

| #   | Screen                                                                                                   | Looks like                  | What's new                                                                                                |
| --- | -------------------------------------------------------------------------------------------------------- | --------------------------- | --------------------------------------------------------------------------------------------------------- |
| 1   | [Workspace](previews/ship-a-feature/1-workspace.png)                                                     | Cursor, Codex               | Two repos, one session. The diff hides until you guess. A context ring on each arm                        |
| 2   | [Compare](previews/ship-a-feature/2-compare.png)                                                         | A code review               | Your guess is a pin in the diff, like a review comment                                                    |
| 3   | [Brain map: Graph](previews/learn-a-new-codebase/3-graph.png)                                            | Obsidian's graph view       | Global. Repos fold into clusters, and repos you didn't touch this month fade                              |
| 4   | [Brain map: Repo map](previews/learn-a-new-codebase/4-repo-map.png)                                      | A disk-usage map            | One repo. Click a folder to open it. Code you never read shows dashed                                     |
| 5   | [Menu bar](previews/delegate-to-a-bot/5-menu-bar.png)                                                    | Raycast, 1Password          | One practice card while you wait, in the menu bar                                                         |
| 6   | [Command palette](previews/scale/6-palette.png)                                                          | Raycast, Linear             | tako picks the folder, the loop, and how much learning                                                    |
| 7   | [Bots](previews/delegate-to-a-bot/7-bots.png)                                                            | Linear inbox, Notion agents | Each bot gets a face. A stuck bot asks, never guesses                                                     |
| 8   | [New session](previews/ship-a-feature/8-new-session.png)                                                 | Claude, ChatGPT new chat    | ⌘N opens an empty chat. Add folders in the composer or the top bar                                        |
| 9   | [Repos](previews/repos-and-settings/9-repos.png)                                                         | Linear team settings        | The learning dial, skills, and business knowledge follow the repo                                         |
| 10  | [Plan, loop and arms](previews/ship-a-feature/10-plan.png)                                               | Cursor plan mode            | You pick a loop, not arms. Each arm shows its model and where it came from                                |
| 11  | [Diff story and PRs](previews/ship-a-feature/11-diff-story.png)                                          | A GitHub PR                 | Why, main change, side effects. You write the summary; tako checks it. A PR's number shows once it exists |
| 12  | [Editor](previews/ship-a-feature/12-editor.png)                                                          | VS Code, Zed                | The agent's line shows only after you type yours                                                          |
| 13  | [Arms](previews/build-your-own/13-arms.png)                                                              | Raycast extensions          | Global or repo for every arm. Each arm shows its model, effort, and where they come from                  |
| 14  | [Loop canvas](previews/build-your-own/14-loop-canvas.png)                                                | n8n, Zapier                 | The canvas and the YAML are the same file. Set a model for the loop or one stage                          |
| 15  | [Bot memory](previews/delegate-to-a-bot/15-bot-memory.png)                                               | A review inbox              | Only outside facts wait for you. tako flags orders that look like facts                                   |
| 16  | [Learning session](previews/practice-and-learning/16-learning.png)                                       | A guided tutorial           | Six short steps. The Reader's map lights up as you trace                                                  |
| 17  | [Practice formats](previews/practice-and-learning/17-practice.png)                                       | Anki, Exercism              | Eight formats, all from your own code, each with its source                                               |
| 18  | [Debug and retro](previews/fix-an-error/18-debug.png)                                                    | An incident review          | Your hypothesis first, and how sure you are. After 3 good runs, tako offers a skill                       |
| 19  | [Notes](previews/notes/19-notes.png)                                                                     | Bear, Obsidian              | A Markdown notes app. Notes from bots and tako are marked                                                 |
| 20  | [Progress](previews/progress/20-progress.png)                                                            | GitHub insights             | Real numbers, no streaks. A ledger of black boxes. Team sharing comes later                               |
| 21  | [First run](previews/onboarding/21-first-run.png)                                                        | Linear, Notion first run    | The whole app at once. A small notice of what tako found. The tour on top                                 |
| 22  | [Schedules](previews/delegate-to-a-bot/22-schedules.png)                                                 | Cron dashboards             | Scripts at set times, apart from bots. A failed run has Ask an agent                                      |
| 23  | [Ask an agent](previews/fix-an-error/23-ask-an-agent.png)                                                | A bug report form           | tako writes the first message from the error and removes secrets                                          |
| 24  | [Settings: Knowledge library](previews/repos-and-settings/24-knowledge-library.png)                      | macOS System Settings       | Search by meaning is off until you turn it on                                                             |
| 25  | [Tour, step 4](previews/onboarding/25-tour-step-4.png)                                                   | Product tours               | The tour runs in your first real session                                                                  |
| 26  | [Bots empty, tour step 8](previews/onboarding/26-bots-empty.png)                                         | Linear empty states         | Ideas, not a blank list. Skipped steps wait in the checklist                                              |
| 27  | [Empty states](previews/onboarding/27-empty-states.png)                                                  | Linear empty states         | Each page says what it's for and gives one thing to do                                                    |
| 28  | [Settings: General](previews/repos-and-settings/28-general.png)                                          | macOS System Settings       | Every setting is a line in `~/.tako/settings.yaml`                                                        |
| 29  | [Settings: Agents and models](previews/repos-and-settings/29-agents-and-models.png)                      | Zed external agents         | Your agents, your login. One default agent, model, and effort for every arm                               |
| 30  | [Settings: Loops and learning](previews/repos-and-settings/30-loops-and-learning.png)                    | macOS System Settings       | Your default loop and the learning dial for new repos                                                     |
| 31  | [Settings: Notifications](previews/repos-and-settings/31-notifications.png)                              | macOS Notifications         | Learning prompts stay in tako. A stuck bot notifies                                                       |
| 32  | [Settings: Dictation](previews/repos-and-settings/32-dictation.png)                                      | macOS Dictation             | Local models. Your voice never leaves your Mac                                                            |
| 33  | [Settings: Privacy and data](previews/repos-and-settings/33-privacy-and-data.png)                        | macOS Privacy               | Plain files. You can't turn off secrets removal                                                           |
| 34  | [Settings: Tour and checklist](previews/repos-and-settings/34-tour-and-checklist.png)                    | Linear onboarding           | Skipped steps wait here, with no nagging                                                                  |
| 35  | [Settings: MCP servers](previews/repos-and-settings/35-mcp-servers.png)                                  | Zed context servers         | Add a server once. Every agent gets it over ACP. Add with an agent                                        |
| 36  | [Model picker](previews/ship-a-feature/36-model-picker.png)                                              | Claude, Cursor model picker | Pick the agent, model, and effort for this session. Arms that set their own keep them                     |
| 37  | [Permission prompt](previews/ship-a-feature/37-permission-prompt.png)                                    | Claude Code's prompt        | The arm and its agent ask. Allow once, Always allow, or Deny                                              |
| 38  | [Always allow](previews/ship-a-feature/38-always-allow.png)                                              | Claude Code's prompt        | Edit the rule tako suggests, then save it global or in the repo                                           |
| 39  | [Ask an agent: a long log, folded](previews/fix-an-error/39-long-log-folded.png)                         | GitHub Actions logs         | The log shows its last 6 lines, where the error is                                                        |
| 40  | [Ask an agent: a long log, opened](previews/fix-an-error/40-long-log-opened.png)                         | GitHub Actions logs         | Only the log scrolls, by whole lines                                                                      |
| 42  | [Failed arm](previews/fix-an-error/42-failed-arm.png)                                                    | An error in a chat          | **Start again** and **Ask an agent** at the end of the transcript                                         |
| 43  | [Palette: empty search](previews/scale/43-palette-empty.png)                                             | Raycast                     | What needs you, your newest sessions, then the actions                                                    |
| 44  | [Palette: actions and files](previews/scale/44-palette-actions-files.png)                                | Raycast, VS Code            | Files from every folder of the session, each with its repo                                                |
| 45  | [Palette: a session can't start](previews/scale/45-palette-error.png)                                    | Raycast                     | The error shows under the field, and your text stays                                                      |
| 46  | [Palette: files that can't be read](previews/scale/46-palette-files-error.png)                           | Raycast                     | The error stays in its group, and the other groups work                                                   |
| 47  | [Palette: `takod` is down](previews/scale/47-palette-takod-down.png)                                     | Raycast                     | Rows that need `takod` say "Waiting for takod…"                                                           |
| 48  | [Palette over another app](previews/scale/48-palette-over-app.png)                                       | Raycast, Spotlight          | ⌥ Space, with **Change shortcut** in the footer the first time                                            |
| 49  | [Palette: another app has the shortcut](previews/scale/49-palette-shortcut-taken.png)                    | Raycast                     | The footer says why ⌥ Space doesn't work                                                                  |
| 50  | [Push and open the PRs](previews/ship-a-feature/50-review-card.png)                                      | GitHub Desktop              | One row per repo, in merge order. Leave a repo out, or change a title                                     |
| 51  | [`gh` is missing](previews/ship-a-feature/51-no-gh.png)                                                  | Raycast                     | Shows when you open the summary, before you press **Open 3 PRs**                                          |
| 52  | [`gh` isn't signed in](previews/ship-a-feature/52-gh-signed-out.png)                                     | Raycast                     | The command to copy. tako never signs in for you                                                          |
| 53  | [Diff as a story, on GitLab](previews/ship-a-feature/53-diff-story-gitlab.png)                           | Devin                       | "Pull requests (merge requests)" once. The rest says PR                                                   |
| 54  | [A possible secret](previews/ship-a-feature/54-possible-secret.png)                                      | GitHub push protection      | The file and the line, never the value. **Cancel** is the dark button                                     |
| 55  | [Delete a session](previews/ship-a-feature/55-delete-session.png)                                        | GitHub Desktop              | The files you lose, per repo. Files git ignores go too                                                    |
| 56  | [Plan: a skipped step](previews/ship-a-feature/56-plan-skipped-step.png)                                 | Cursor plan mode            | Crossed out in its place, with **Undo**. **Skip** shows on hover                                          |
| 57  | [Plan: a step you edit](previews/ship-a-feature/57-plan-edit-step.png)                                   | Linear                      | The badge is a menu of the session's repos                                                                |
| 58  | [Plan: what tako found](previews/ship-a-feature/58-plan-found.png)                                       | Linear filters              | The intent, the area, and the stakes. Change each one before **Go**                                       |
| 59  | [Compare: folded](previews/ship-a-feature/59-compare-folded.png)                                         | A chat accordion            | One row for a right guess, and the session doesn't need you                                               |
| 60  | [Compare: a gap](previews/ship-a-feature/60-compare-gap.png)                                             | A chat accordion            | An outline tag, "No guess", and the reason. Never red                                                     |
| 61  | [A push is rejected](previews/ship-a-feature/61-push-rejected.png)                                       | GitHub Desktop              | No PR opens. **Ask an agent** is the dark button                                                          |
| 62  | [The second PR fails](previews/ship-a-feature/62-second-pr-fails.png)                                    | GitHub Desktop              | The first PR stays open. **Try again** goes on from the second                                            |
| 63  | [A session's menu](previews/ship-a-feature/63-session-menu.png)                                          | A macOS context menu        | One row: **Delete session**                                                                               |
| 64  | [Delete: only ignored files](previews/ship-a-feature/64-delete-ignored-files.png)                        | GitHub Desktop              | tako asks before it deletes a file like `.env`                                                            |
| 65  | [Delete: a repo's folder is gone](previews/ship-a-feature/65-delete-folder-gone.png)                     | GitHub Desktop              | tako says what it can't check. **Delete anyway** or **Keep session**                                      |
| 66  | [A kept branch after a delete](previews/ship-a-feature/66-kept-branch.png)                               | The notice in screen 21     | The branch's name, and why tako kept it                                                                   |
| 67  | [A session's menu, while an arm works](previews/ship-a-feature/67-session-menu-arm-working.png)          | A macOS context menu        | **Delete session** is gray, and says "Stop its arms first"                                                |
| 68  | [Terminal](previews/terminal/68-terminal.png)                                                            | VS Code, Zed                | The row under the tabs lists the terminals, each with its repo                                            |
| 69  | [Terminal colors](previews/terminal/69-colors.png)                                                       | A terminal's color theme    | tako's own 16 colors, in light and dark                                                                   |
| 70  | [Open and switch terminals](previews/terminal/70-open-and-switch.png)                                    | VS Code                     | **+ New** lists the session's folders and the worktrees of the arms                                       |
| 71  | [When a shell ends](previews/terminal/71-shell-ends.png)                                                 | iTerm2                      | The last screen stays until you close it                                                                  |
| 72  | [An agent's CLI in the Terminal tab](previews/terminal/72-agent-cli.png)                                 | Zed external agents         | The composer is off while the arm is in its CLI                                                           |
| 73  | [Questions about terminals](previews/terminal/73-questions.png)                                          | Terminal.app                | tako names each program that would stop                                                                   |
| 74  | [Links, input methods, and the clipboard](previews/terminal/74-links-and-clipboard.png)                  | Ghostty                     | The real address shows before you click                                                                   |
| 75  | [Editor, expanded](previews/editor/75-expanded.png)                                                      | Zed                         | The session's top bar stays                                                                               |
| 76  | [Files with limits, and a failed save](previews/editor/76-limits-and-failed-save.png)                    | VS Code                     | The status line says why. A failed save never loses your text                                             |
| 77  | [When a file changes on disk](previews/editor/77-changed-on-disk.png)                                    | VS Code                     | The banner names the arm that changed the file                                                            |
| 78  | [tako's syntax theme](previews/editor/78-tako-syntax-theme.png)                                          | GitHub                      | Six colors that read well on every background                                                             |
| 79  | [Built-in syntax themes](previews/editor/79-built-in-syntax-themes.png)                                  | VS Code's theme list        | The themes keep tako's background                                                                         |
| 80  | [A failed arm starts again](previews/fix-an-error/80-starting-again.png)                                 | A chat                      | The red box turns gray, and its buttons go. Same worktree, same model                                     |
| 81  | [Start again was refused](previews/fix-an-error/81-start-again-refused.png)                              | An error in a chat          | The first error stays. A line in bold says why the arm can't start                                        |
| 82  | [A new agent session](previews/fix-an-error/82-new-agent-session.png)                                    | A chat                      | A line marks what the agent doesn't know                                                                  |
| 83  | [A failed arm after `takod` restarted](previews/fix-an-error/83-failed-arm-after-restart.png)            | An error in a chat          | The error, and why the transcript is empty                                                                |
| 84  | [A failed turn](previews/fix-an-error/84-failed-turn.png)                                                | An error in a chat          | The arm still runs, so you write to it to go on                                                           |
| 85  | [Delete: a gone folder and changes](previews/ship-a-feature/85-delete-gone-and-changes.png)              | GitHub Desktop              | One question for both. **Delete anyway** or **Keep session**                                              |
| 86  | [After a merge: a kept worktree](previews/ship-a-feature/86-worktree-kept.png)                           | A chat                      | tako says which file it kept, and where                                                                   |
| 87  | [After a merge: uncommitted changes](previews/ship-a-feature/87-worktree-question.png)                   | GitHub Desktop              | tako asks before it deletes the worktree                                                                  |
| 88  | [The editor's menu](previews/editor/88-menu.png)                                                         | VS Code                     | **Cut**, **Copy**, **Paste**, and **New terminal here**. Code intelligence adds the rest                  |
| 89  | [Choose when a language server runs](previews/editor/89-language-server-choice.png)                      | A permission prompt         | Two questions, each with what it lets the repo do. Nothing starts before you answer                       |
| 90  | [A changed program file](previews/editor/90-changed-program-file.png)                                    | A code review               | The change to a file that picks which programs run. **Not now** is the dark button                        |
| 91  | [The language server's states](previews/editor/91-language-server-states.png)                            | VS Code, Zed                | The status line says why a server is off, and has one button                                              |
| 92  | [Repos: language servers](previews/repos-and-settings/92-repos-language-servers.png)                     | Linear team settings        | The same two choices, per repo and per language                                                           |
| 93  | [Palette: pick a folder](previews/scale/93-palette-pick-folder.png)                                      | Raycast                     | **Tab** shows your repo folders. Your text stays above the list                                           |
| 94  | [Palette: the folder's other states](previews/scale/94-palette-folder-states.png)                        | Raycast                     | No match, a picked folder, and no session yet                                                             |
| 95  | [A delete failed](previews/ship-a-feature/95-delete-failed.png)                                          | GitHub Desktop              | What git said, **Try again**, and **Ask an agent**. The session stays                                     |
| 96  | [A delete failed: an arm works](previews/ship-a-feature/96-delete-failed-arm-working.png)                | GitHub Desktop              | tako names the arm that works. Nothing is deleted                                                         |
| 97  | [A delete is running](previews/ship-a-feature/97-deleting.png)                                           | A download in a list        | The row is gray, and says "Deleting…"                                                                     |
| 98  | [Delete: commits in submodules](previews/ship-a-feature/98-delete-submodule-commits.png)                 | GitHub Desktop              | The commits you lose, per submodule. The branch tako keeps doesn't have them                              |
| 99  | [Delete: changes and submodules](previews/ship-a-feature/99-delete-changes-and-submodules.png)           | GitHub Desktop              | One question for the files and the commits                                                                |
| 100 | [Delete: a gone folder and ignored files](previews/ship-a-feature/100-delete-gone-and-ignored-files.png) | GitHub Desktop              | One question for both. **Delete anyway** or **Keep session**                                              |
| 101 | [Files tab](previews/ship-a-feature/101-files-tab.png)                                                   | VS Code, Zed                | Every changed file, A to Z per repo, with its counts or the arm that works on it                          |
| 102 | [Files with no lines to show](previews/ship-a-feature/102-files-with-no-lines.png)                       | GitHub                      | One line says why: loading, failed, binary, too big, a submodule, a git filter, a rename, or a new mode   |
| 103 | [Changed words](previews/ship-a-feature/103-changed-words.png)                                           | GitHub, Zed                 | A stronger color behind the words that changed                                                            |
| 104 | [A gone worktree, and too many files](previews/ship-a-feature/104-worktree-gone-and-too-many-files.png)  | A code review               | The other repo's files still show. A list over 5,000 files says so                                        |
| 105 | [Narrow window: the thread](previews/ship-a-feature/105-narrow-thread.png)                               | A browser with tabs         | Under 1,180 px, the thread is the first tab                                                               |
| 106 | [Narrow window: the diff](previews/ship-a-feature/106-narrow-diff.png)                                   | A browser with tabs         | You see one tab at a time, down to 900 px                                                                 |
| 107 | [After a merge: submodule commits](previews/ship-a-feature/107-worktree-submodule-commits.png)           | GitHub Desktop              | tako asks before it removes a worktree with submodule commits that aren't pushed                          |
| 108 | [Starting again between turns](previews/fix-an-error/108-starting-again-between-turns.png)               | Claude Code                 | The arm failed between turns, and starts again                                                            |
| 109 | [New session: no folder yet](previews/ship-a-feature/109-new-session-no-folder.png)                      | Claude, ChatGPT new chat    | **Pick a folder** is dashed. You can type first, and the send button is gray until you pick one           |
| 110 | [The folder menu](previews/ship-a-feature/110-folder-menu.png)                                           | Claude, Cursor model picker | Check more than one folder. The chip and the top bar name each one                                        |
| 111 | [Palette: actions that can't run now](previews/scale/111-palette-gray-actions.png)                       | Raycast                     | The action shows in gray, with a short reason at the right                                                |
| 112 | [Close the editor](previews/editor/112-close-the-editor.png)                                             | VS Code, Zed                | The × at the end of the head does what ⌘W does. With unsaved text, it asks first                          |
| 113 | [When tako can't read a file](previews/editor/113-cant-read-a-file.png)                                  | Zed                         | Why tako can't open it: not there anymore, permission denied, blocked by macOS, or a folder               |
| 114 | [Narrow window: the editor](previews/editor/114-narrow-editor.png)                                       | A browser with tabs         | Under 1,180 px, the editor takes the thread's place. The tabs are **Thread** and **Editor**               |
| 115 | [Narrow window: back in the thread](previews/editor/115-narrow-thread.png)                               | A browser with tabs         | The **Editor** tab stays while the file is open. Its blue dot means unsaved text                          |
| 116 | [A path in the thread](previews/editor/116-path-in-the-thread.png)                                       | Zed                         | A path gets a line under it only with the mouse on it. A click opens the file at that line                |
| 117 | [Search in a file](previews/editor/117-search-in-a-file.png)                                             | VS Code, Zed                | ⌘F. gpui-component's search: match case, whole word, and replace                                          |
| 118 | [Editor, expanded, in dark](previews/editor/118-expanded-dark.png)                                       | VS Code, Zed                | Screen 75 in dark                                                                                         |
| 119 | [Files with limits, and a failed save, in dark](previews/editor/119-limits-and-failed-save-dark.png)     | Zed                         | Screen 76 in dark                                                                                         |
| 120 | [When a file changes on disk, in dark](previews/editor/120-changed-on-disk-dark.png)                     | VS Code, Zed                | Screen 77 in dark                                                                                         |
| 121 | [The editor's menu, in dark](previews/editor/121-menu-dark.png)                                          | VS Code                     | Screen 88 in dark                                                                                         |
| 122 | [Right pane: no changed files](previews/ship-a-feature/122-no-changes-yet.png)                           | Screen 70                   | In light and dark. Each empty tab says what will show there and gives one next step                       |
| 123 | [Folder menu: the row you're on](previews/ship-a-feature/123-folder-menu-row.png)                        | macOS focus ring            | In light and dark. A checked row is gray. The row you're on has a blue border. A row can have both        |

## Brain map

Two views of the same data:

- **Graph** (default): global. Round nodes are concepts, square nodes are code. Repos form clusters. A **bridge** links a concept you know in one repo to the same concept in code you never read.
- **Repo map**: one repo at a time, as a treemap. Pick the repo at the top.

## Bot faces

Each bot picks a face: a robot, a cat, a ghost, a frog, its initials, or any image you upload. tako saves the face in the bot's file. The faces are components on the Shared page, next to the logo.

## Colors

| Use                  | Hex       |
| -------------------- | --------- |
| Text                 | `#18181B` |
| Muted text           | `#71717A` |
| Borders              | `#E4E4E7` |
| Sidebar              | `#F7F7F8` |
| Nav highlight        | `#E9E9EC` |
| tako blue            | `#1C4D8D` |
| Your guess, practice | `#BDE8F5` |
| Error                | `#B91C1C` |
| Soon                 | `#B45309` |
| Success              | `#15803D` |

Fonts: Inter for UI, JetBrains Mono for code. The Shared page has every color and pattern. The app's full palette, with its dark values, is in [TDD 0009](../docs/tdds/0009-theme.md#color-roles).

## Research

What other tools do, and what we take from them: [research.md](research.md).
