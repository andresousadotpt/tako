# Fixes after the ADRs

What the mockups must change to match the [ADRs](../docs/adrs/README.md). The user accepted the ADRs on 2026-12-18. Checked against the previews on 2026-12-18; some screens changed since, so check each item first.

- **Must fix:** the screen goes against an ADR.
- **Should fix:** something is missing, or a name doesn't match the [glossary](../GLOSSARY.md).

## Waiting for approval

New drawings, and one change to a screen you approved. Nobody builds them until the user approves them.

| #   | Screen                                                                                                   | Plan                                                                                                      |
| --- | -------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------- |
| 65  | [Delete: a repo's folder is gone](previews/ship-a-feature/65-delete-folder-gone.png), a new sentence     | [Removing worktrees](../docs/tdds/0011-git.md#removing-worktrees)                                         |
| 93  | [Palette: pick a folder](previews/scale/93-palette-pick-folder.png)                                      | [Start a session from the palette](../docs/tdds/0013-command-palette.md#start-a-session-from-the-palette) |
| 94  | [Palette: the folder's other states](previews/scale/94-palette-folder-states.png)                        | [Start a session from the palette](../docs/tdds/0013-command-palette.md#start-a-session-from-the-palette) |
| 95  | [A delete failed](previews/ship-a-feature/95-delete-failed.png)                                          | [Removing worktrees](../docs/tdds/0011-git.md#removing-worktrees)                                         |
| 96  | [A delete failed: an arm works](previews/ship-a-feature/96-delete-failed-arm-working.png)                | [Removing worktrees](../docs/tdds/0011-git.md#removing-worktrees)                                         |
| 97  | [A delete is running](previews/ship-a-feature/97-deleting.png)                                           | [Removing worktrees](../docs/tdds/0011-git.md#removing-worktrees)                                         |
| 98  | [Delete: commits in submodules](previews/ship-a-feature/98-delete-submodule-commits.png)                 | [Removing worktrees](../docs/tdds/0011-git.md#removing-worktrees)                                         |
| 99  | [Delete: changes and submodules](previews/ship-a-feature/99-delete-changes-and-submodules.png)           | [Removing worktrees](../docs/tdds/0011-git.md#removing-worktrees)                                         |
| 100 | [Delete: a gone folder and ignored files](previews/ship-a-feature/100-delete-gone-and-ignored-files.png) | [Removing worktrees](../docs/tdds/0011-git.md#removing-worktrees)                                         |
| 101 | [Files tab](previews/ship-a-feature/101-files-tab.png)                                                   | [The Story tab](../docs/tdds/0011-git.md#the-story-tab)                                                   |
| 102 | [Files with no lines to show](previews/ship-a-feature/102-files-with-no-lines.png)                       | [The Story tab](../docs/tdds/0011-git.md#the-story-tab)                                                   |
| 103 | [Changed words](previews/ship-a-feature/103-changed-words.png)                                           | [The Story tab](../docs/tdds/0011-git.md#the-story-tab)                                                   |
| 104 | [A gone worktree, and too many files](previews/ship-a-feature/104-worktree-gone-and-too-many-files.png)  | [The Story tab](../docs/tdds/0011-git.md#the-story-tab)                                                   |
| 105 | [Narrow window: the thread](previews/ship-a-feature/105-narrow-thread.png)                               | [The Story tab](../docs/tdds/0011-git.md#the-story-tab)                                                   |
| 106 | [Narrow window: the diff](previews/ship-a-feature/106-narrow-diff.png)                                   | [The Story tab](../docs/tdds/0011-git.md#the-story-tab)                                                   |

Screen 65 said "web's folder is gone, so tako can't check its files." It now says "…its files or its branches.", like screen 85.

Screen 103 also shows three parts of the diff as gpui-component draws them. Screens 2 and 11 don't have them, so they wait for approval too: two columns of line numbers, 19 px rows, and a row for unchanged lines.

## Every screen

- **Must fix.** The dictation key is **right ⌘**. Replace ⌥ and `fn` in every composer, the editor, and [Dictation](previews/repos-and-settings/32-dictation.png). See [0007](../docs/adrs/0007-dictation.md).
- **Should fix.** Use glossary names: **Learn**, not "Full learning". **Ship**, not "Ship mode". The profile name is **Claude Code**, not "Claude".
- **Should fix.** American spelling: "colors", "practice".
- **Should fix.** Use one tako version and one agent version on every screen.

## Ship a feature

- **Must fix, [12-editor](previews/ship-a-feature/12-editor.png).** Dictation shows words while you talk. Parakeet doesn't stream. Show recording (a waveform and the time), then "Transcribing…", then the text.
- **Should fix, attach popover.** `tako attach` opens one arm, so let the user pick the arm. Add the state "This agent can't open in a terminal". See [0003](../docs/adrs/0003-agents.md).
- **Should fix, [10-plan](previews/ship-a-feature/10-plan.png) and [8-new-session](previews/ship-a-feature/8-new-session.png).** Each arm shows its agent, model, effort, and where it came from: "Sonnet 5.5 · low · from the loop". You can change them before **Go**. See [RFC 0001](../docs/rfcs/0001-token-use.md).
- **Should fix.** Show tokens per arm and per session, and the context bar ("84k / 200k").

## Fix an error

- **Should fix, [18-debug](previews/fix-an-error/18-debug.png).** "One more time, with a blank", not "with a gap". A gap means "I don't know this". See [The skill dial](../docs/learning/model.md#the-skill-dial).

## Practice and learning sessions

- **Should fix, [17-practice](previews/practice-and-learning/17-practice.png).** The header says "3 ready", the same as the sidebar, not "3 due today". See [The Practice page](../docs/learning/practice.md#the-practice-page).
- **Should fix, [17-practice](previews/practice-and-learning/17-practice.png).** Rename the format "Coding gap" to "Coding exercise", and its prompt to "Fill the blank…".
- **Should fix, [17-practice](previews/practice-and-learning/17-practice.png).** Add the empty state: "Nothing ready. Next item on Friday."

## Build your own

- **Should fix, [13-arms](previews/build-your-own/13-arms.png).** Default arms set no model. Show "Your default".
- **Should fix, [14-loop-canvas](previews/build-your-own/14-loop-canvas.png).** Nodes say "Claude Code", with the model only when the loop sets one.

## Delegate to a bot

- **Must fix, [5-menu-bar](previews/delegate-to-a-bot/5-menu-bar.png).** Add **Stop all and quit** at the bottom. Add one practice item as a line; clicking it opens a flash round. Add "Update ready" when an update waits. See [0002](../docs/adrs/0002-process-model.md).
- **Should fix, [5-menu-bar](previews/delegate-to-a-bot/5-menu-bar.png).** "Claude wants to run…" names the arm and the agent.
- **Should fix, [22-schedules](previews/delegate-to-a-bot/22-schedules.png).** Add a run missed during sleep: "Ran at 08:14. The Mac was asleep at 03:00".
- **Should fix, [7-bots](previews/delegate-to-a-bot/7-bots.png).** Each bot shows its permission mode and "Sandbox". A bot that reads issues or email can't pick Auto review or Full access. Its report lists what tako blocked, with **Allow and run again**. See [0014](../docs/adrs/0014-trust-sandbox.md).
- **Should fix, [26-bots-empty](previews/onboarding/26-bots-empty.png).** "Morning inbox" needs an email MCP server. Say so on the idea.

## Repos and settings

- **Must fix, [29-agents-and-models](previews/repos-and-settings/29-agents-and-models.png).** No "% of your Claude plan". Show tokens per agent and per bot.
- **Should fix, [29-agents-and-models](previews/repos-and-settings/29-agents-and-models.png).** Replace the placeholder "Edit only in its worktree". Add **Permission mode for sessions**: Accept edits, **Permission rules** with **Edit**, and **Permission mode for new bots**: Ask. See [0013](../docs/adrs/0013-permission-modes.md).
- **Should fix, [29-agents-and-models](previews/repos-and-settings/29-agents-and-models.png).** Replace the model per agent and the "Default agent" row with one **Default**: agent, model, effort.
- **Should fix, [29-agents-and-models](previews/repos-and-settings/29-agents-and-models.png).** Rename the permission mode "Auto" to **Auto review**.
- **Must fix, [32-dictation](previews/repos-and-settings/32-dictation.png).** Remove Whisper. Language picks from Parakeet's 25 languages. Parakeet shows its download states: not downloaded, downloading, ready.
- **Should fix, [24-knowledge-library](previews/repos-and-settings/24-knowledge-library.png).** Search by meaning starts off. The local model is **Qwen3-Embedding-0.6B**, not EmbeddingGemma. "Your own provider's API" shows a warning that files leave your Mac. See [0005](../docs/adrs/0005-storage-search.md).
- **Should fix, [28-general](previews/repos-and-settings/28-general.png).** "tako attach opens an arm in the agent's own CLI". Update channel stays: Stable or Beta.
- **Should fix, [33-privacy-and-data](previews/repos-and-settings/33-privacy-and-data.png).** Add **Disk encryption** (FileVault on or off) and a **Cloud** list of what leaves your Mac. Crash reports are stack traces; **Send** opens a GitHub issue draft.
- **Should fix, [9-repos](previews/repos-and-settings/9-repos.png).** Add the git host (GitHub, GitLab, or unknown, with `gh` or `glab` signed in), the base remote, the repo's MCP servers, and its trust state.
- **Should fix, [35-mcp-servers](previews/repos-and-settings/35-mcp-servers.png).** "Add with an agent", not "Ask an agent to add it". Repo servers show "Not trusted" until you trust the repo.
- **Must fix, [35-mcp-servers](previews/repos-and-settings/35-mcp-servers.png).** `sentry` reaches Codex through the MCP relay, so drop "Codex can't take sse servers, so Codex arms don't get it". `linear` holds a Keychain value, so **Add to an agent** is off, with the reason, not "Added". See [TDD 0007](../docs/tdds/0007-mcp.md#deliver).

## Onboarding

- **Should fix, [21-first-run](previews/onboarding/21-first-run.png).** "Claude Code · signed in", not "found Claude Code login".

## New screens

1. **Trust this repo?** Lists what the repo would run (MCP server commands, bots, arms and their tools, rules). **Trust** or **Not now**. A second state shows the diff when those files change. See [0014](../docs/adrs/0014-trust-sandbox.md).
2. **Update waits.** "Update ready. Installs when 3 arms finish", with **Stop and update now**.
3. **Rate limit.** An arm paused: "Paused: Claude Code limit. Resumes at 14:00".
4. **No agent found.**
5. **Crash report consent** for "Ask each time".
6. **Bot setup:** permission mode, rules, MCP servers, trigger, and the webhook note "Needs your own tunnel".
7. **Token panel** per session and arm.
8. **About** window with the NVIDIA Parakeet credit.
9. **First run:** the macOS "background item added" notice, and FileVault off.
