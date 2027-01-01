# 0024 Repos page

**Status:** Accepted · 2026-12-30

## Context

The Repos page lists your repos. There you change the settings that follow one repo into every session: its learning dial, its default loop, and its language servers. [Issue #182](https://github.com/andresousadotpt/tako/issues/182) asks for it.

The screens:

- [Screen 9](../../design/previews/repos-and-settings/9-repos.png): the list, and the panel of the repo you picked.
- [Screen 92](../../design/previews/repos-and-settings/92-repos-language-servers.png): language servers in that panel. The [fixes](../../design/fixes.md#editor) give two choices a new text.
- [Screen 254](../../design/previews/repos-and-settings/254-repos-states.png): your default or the repo's own, no results, and what goes wrong.
- Screens [255](../../design/previews/repos-and-settings/255-repos-narrow-list.png) and [256](../../design/previews/repos-and-settings/256-repos-narrow-repo.png): under 1,180 px, you see the list or one repo. **All repos** goes back to the list.

### What exists today

- **The list.** `repo.list` gives each repo with its folders, and the day each folder was last used ([TDD 0013](0013-command-palette.md)).
- **The file.** `~/.tako/repos/<repo ID>/settings.yaml` holds the repo's settings ([TDD 0003](0003-storage.md#tako)). `takod` reads `learning_dial` and `default_loop` there when a task starts. To change them, you edit the file by hand.
- **Business knowledge.** `knowledge.md` in the same folder ([TDD 0021](0021-learner-model.md#business-knowledge)).
- **Language servers.** You choose when one runs, but only in the editor, with a file open ([TDD 0012](0012-editor.md)).
- **Repos** in the sidebar opens an empty page.

## Goals

- The page shows every repo a session has opened, with what applies there now.
- You change a repo's dial, loop, and language servers with no file to edit.
- You go back to your own dial or loop in one click.
- A comment in `settings.yaml` stays. So does a change you made outside tako.
- The app never names a path or a key. `takod` knows the few settings the page can change, and checks each value.
- The page is never an easier way to run a repo's code than the editor's card.
- Under 100 ms to open with 128 repos.

## Non-goals

- **Open repo map.** The map isn't built yet.
- **How much you know of a repo,** like "58% known". TDD 0021 says how to count it, but nothing counts it per repo yet.
- **Rules and skills.** `takod` doesn't look for `AGENTS.md` files or skills yet.
- **"Keep this rule?" on the page.** tako offers a rule in the session where you said it.
- **Editing business knowledge.** The file is yours to edit.

## Design

### What each row reads and writes

| Row                | Reads                                                         | Writes                               |
| ------------------ | ------------------------------------------------------------- | ------------------------------------ |
| The list           | `repo.list`                                                   | Nothing                              |
| Learning           | `learning_dial` of the repo, else yours, else Balanced        | `learning_dial` in the repo's file   |
| Default loop       | `default_loop` of the repo, else yours, else Auto             | `default_loop` in the repo's file    |
| Folders            | `repo.list`                                                   | Nothing                              |
| Language servers   | `language_servers` in the repo's file, and the program files  | The same key, and the accepted files |
| Business knowledge | `knowledge.md`, one row for each line that starts with a dash | Nothing                              |

- **What applies now** is what the page shows, so a repo with no dial of its own shows yours. `takod` picks the same way when a task starts.
- **Use my default** shows next to a dial or a loop that's in the repo's own file. It takes that line out, so yours applies again, also when you change yours later. A row that already uses yours says **Your default**.
- **The list** starts with the repo you used last. A plain folder isn't a repo, so it isn't in the list.
- **The search** looks at the name, the repo ID, and the folders. Every word you type must be there.
- **The panel** shows the repo you picked. When the search or the filter hides it, the panel shows the first repo in the list.

### Messages

| Message                             | What it does                                                                                                                                 |
| ----------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------- |
| `repo_settings.list`                | The dial and the loop in every repo's own file, and why a file can't be read                                                                 |
| `repo_settings.set`                 | Save one of them: a repo ID, `learning_dial` or `default_loop`, and the value. With no value, it takes the line out                          |
| `business_knowledge.list`           | A repo's rules, without their dates, the path of the file, and why it can't be read                                                          |
| `language_server.choices_in_a_repo` | What `language_server.choices` gives, for a repo and a language, and how many program files you accepted. Nothing when you chose nothing yet |
| `language_server.choose_in_a_repo`  | Saves what `language_server.choose` saves, for a repo and a language. It never makes the first choice                                        |

`takod` checks each message that names a repo:

- **The repo ID** must be one that `repo.list` gives, and not a plain folder. So an ID can't lead to another path.
- **The dial** must be `learn`, `balanced`, or `ship`.
- **The loop** must be `auto`, or a loop that runs in that repo and that tako can read.
- **What the app showed** goes along, like in `settings.set`, also for a language server's choice. If the file says something else by now, `takod` saves nothing, and the page shows the file's value.

`takod` already watches `repos/`. After a change there, it sends `arm_file.changed`, and the page reads again.

### Language servers

The choice decides which programs of a repo run on your Mac. So both ways to choose share one code path in `takod`: the same review of the program files, the same digest, and the same check before each start.

- **Which folder.** The page has no file open, so `takod` picks the folder: the one you used last that is still there, still has the same repo ID, and isn't an arm's worktree. The review shows the program files of that folder.
- **Other folders and worktrees.** Before a server starts there, `takod` checks the program files in that place. One that differs from what you accepted keeps it off, and the editor asks.
- **The review.** **Off** saves at once. Any other answer saves at once only when you accepted every program file before and nothing keeps the server off. Else the editor's card opens over the page, with the files.
- **One save at a time.** You can't pick again for a language until its last answer is saved. So **Off** never loses to an earlier answer.
- **Files you didn't accept yet.** The row counts them, like "You accepted 1 of 2 program files." **Show** opens the card.
- **A choice you can't pick** is gray in the menu and says why, like in the card.
- **Ask an agent keeps your answers,** like in the editor. When you come back to the page, the card is open with them, until you save or cancel.
- **A file changed while you read it:** `takod` refuses with `-32014`, and the card shows the new version.
- **No choice yet:** the page shows nothing for that language, and `takod` looks at no file. You choose the first time in the editor, and `takod` refuses it from the page.
- **No folder left:** when no folder of the repo is there, `takod` can't show its program files, so it refuses with `-32004`.
- **Trust** stays its own question. In a repo you don't trust, no server starts, whatever you pick.

### Parts

| Part                         | Where                    | Its one job                                          |
| ---------------------------- | ------------------------ | ---------------------------------------------------- |
| `repo_settings`              | `crates/protocol/`       | The dial, the loop, and their messages               |
| `repo_settings_methods`      | `crates/takod/src/`      | Read them for every repo, and check and save one     |
| `business_knowledge_methods` | `crates/takod/src/`      | Gets the list                                        |
| `ask`                        | `crates/protocol/`       | Gets the error of a repo list that can't load        |
| `language_server_methods`    | `crates/takod/src/`      | Gets the two messages for a repo                     |
| `repos_page`                 | `crates/app/src/`        | The list, the search, the filters, and the panel     |
| `language_server/form`       | `crates/app/src/editor/` | The answers in the card, for the editor and the page |
| `repo_badge`                 | `crates/app/src/parts/`  | Gets two larger sizes, for a row and for the panel   |

### Errors

[Screen 254](../../design/previews/repos-and-settings/254-repos-states.png) shows them, and [screen 190](../../design/previews/editor/190-language-server-choice-states.png) shows a save that fails in the card. An error in a box and in the card has **Ask an agent**.

| What fails                               | What you see                                                                                                             |
| ---------------------------------------- | ------------------------------------------------------------------------------------------------------------------------ |
| The settings can't be listed             | A box in place of the list: "tako can't list your repos", the reason, and **Try again**                                  |
| A repo's `settings.yaml` is broken       | A box over the rows: "tako can't read settings.yaml", the line, the reason, and **Open file**. You can't change its rows |
| A value in it that tako doesn't know     | "tako can't read "deep" in settings.yaml. Pick one here to fix it."                                                      |
| A save fails                             | "tako couldn't save this:" with the reason, under the row. The row shows the file's value                                |
| A language server's choice can't be read | The reason, in place of its rows                                                                                         |
| `knowledge.md` can't be read             | A box in place of the rules: "tako can't read knowledge.md", the reason, its folder, and **Open file**                   |

## Options

| Option                                             | Verdict                                                                             |
| -------------------------------------------------- | ----------------------------------------------------------------------------------- |
| **A fixed list of settings that `takod` knows**    | **Chosen.** The app can't write another key, like `git.hooks` or `language_servers` |
| `settings.set` with a repo ID and any key          | No: the app could write past the review of program files                            |
| **One read for every repo**                        | **Chosen.** Each row shows its dial, and the filter needs them all                  |
| Read each repo when its row shows                  | No: the filter would miss the repos you haven't scrolled to                         |
| **The page uses the editor's card for the review** | **Chosen.** One card to keep safe                                                   |
| A new review on the page                           | No: two reviews can drift apart, and no mockup shows one                            |

## Checks

- **Speed:** the page shows the list the app already has, then the settings. `takod` reads one small file per repo, off the main thread.
- **CPU:** no timer.
- **Security and privacy:** the checks under [Messages](#messages), and nothing leaves the Mac.
- **Tests:** end to end, each message with a repo that isn't there and a wrong value, a broken file, comments that stay, and a change made outside tako. For language servers, the same safety tests as the editor's choice. **Use my default** with a file that has other lines and comments, and with one that changed outside tako. UI tests for the list, search, filter, sort, each setting, **Use my default**, and a save that fails.

## Plan

1. **The page:** the list, search, sort, filter, dial, default loop, folders, business knowledge, and the count in the sidebar. Also **Use my default**, and the states of screens 254 to 256.
2. **Language servers:** the two messages, the rows, and the editor's card over the page. This step gets a security review of its own.
3. **Side-by-side check** of screens 9, 92, and 254 to 256, in light and dark, with `make previews`.

## Open

- **What the fixes ask for,** with no screen: the git host, the base remote, MCP servers, and trust.
- **Sort.** Screen 9 only shows Recent. The page also has Name.
- **The count.** Screen 9 says 4 in the sidebar and 128 on the page. tako shows every repo in both.
- **"Too many folders to watch"** on the page, from [TDD 0011](0011-git.md).
- **Your own badge color** (#136).
- **A folder you deleted.** The default loop's menu reads the loops of the folder you used last. When that folder is gone, the menu shows only your loops and tako's.

What @andresousadotpt decided on 2027-01-01:

- **The language server's card** opens in the middle of the dimmed page.
- **"You accepted 1 of 2 program files."** is the text for files you didn't accept yet.
- **When a row can't show its value,** the reason in red takes its place.

What @andresousadotpt decided on 2026-12-31:

- **A language with no choice yet** doesn't show on the page. Its row is there after you choose once in the editor, like on screen 92.

What @andresousadotpt decided on 2026-12-30:

- **The plan is accepted,** with **Use my default** added.
- **Screens 254 to 256** show what screen 9 leaves out.

## Sources

- The code of `takod` and the app at commit `a4e26b20`.
