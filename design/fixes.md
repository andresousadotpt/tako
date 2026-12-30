# Fixes after the ADRs

What the mockups must change to match the [ADRs](../docs/adrs/README.md). @andresousadotpt accepted the ADRs on 2026-12-18. Checked against the previews on 2026-12-18; some screens changed since, so check each item first.

- **Must fix:** the screen goes against an ADR.
- **Should fix:** something is missing, or a name doesn't match the [glossary](../GLOSSARY.md).

## Waiting for approval

Nobody builds these drawings until @andresousadotpt approves them.

| #   | Screen                                                                                                                                   | Plan                                                       |
| --- | ---------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------- |
| 247 | [Move an arm to another stage](previews/build-your-own/247-move-an-arm.png), [in dark](previews/build-your-own/247-move-an-arm-dark.png) | [#234](https://github.com/andresousadotpt/tako/issues/234) |
| 248 | [No notes yet](previews/notes/248-no-notes.png), [in dark](previews/notes/248-no-notes-dark.png)                                         | [#59](https://github.com/andresousadotpt/tako/issues/59)   |
| 249 | [Notes with no results](previews/notes/249-no-results.png), [in dark](previews/notes/249-no-results-dark.png)                            | [#59](https://github.com/andresousadotpt/tako/issues/59)   |
| 250 | [Notes in a narrow window: the list](previews/notes/250-narrow-list.png), [in dark](previews/notes/250-narrow-list-dark.png)             | [#59](https://github.com/andresousadotpt/tako/issues/59)   |
| 251 | [Notes in a narrow window: a note](previews/notes/251-narrow-note.png), [in dark](previews/notes/251-narrow-note-dark.png)               | [#59](https://github.com/andresousadotpt/tako/issues/59)   |

## Every screen

- **Must fix.** The dictation key is **right ⌘**. Replace ⌥ and `fn` in every composer, the editor, and [Dictation](previews/repos-and-settings/32-dictation.png). See [0007](../docs/adrs/0007-dictation.md).
- **Should fix.** Use glossary names: **Learn**, not "Full learning". **Ship**, not "Ship mode". The profile name is **Claude Code**, not "Claude".
- **Should fix.** American spelling: "colors", "practice".
- **Should fix.** Use one tako version and one agent version on every screen.
- **Should fix.** A session's top bar shows the mode picker, and **Stop all** while an arm works. Draw it like [187-top-bar-no-room](previews/ship-a-feature/187-top-bar-no-room.png). In a narrow window, **Open in terminal** is an icon: screens 105, 106, 114, 115, 139, 146, 155, 173, and 174.

## Ship a feature

- **Must fix, [12-editor](previews/ship-a-feature/12-editor.png).** Dictation shows words while you talk. Parakeet doesn't stream. Show recording (a waveform and the time), then "Transcribing…", then the text.
- **Should fix, [10-plan](previews/ship-a-feature/10-plan.png) and [8-new-session](previews/ship-a-feature/8-new-session.png).** Each arm shows its agent, model, effort, and where it came from: "Sonnet 5.5 · low · from the loop". You can change them before **Go**. See [RFC 0001](../docs/rfcs/0001-token-use.md).
- **Should fix.** Show tokens per arm and per session, and the context bar ("84k / 200k"). Draw them like [235-token-use](previews/build-your-own/235-token-use.png).
- **Should fix, screens 50, 51, 53, 55, 61–65, 67, 85–87, 96, 98–100, 107, and in [Terminal](previews/terminal/README.md) 68, 70, 72.** The right pane still has a **Story** tab and rows in boxes. Draw it like [11-diff-story](previews/ship-a-feature/11-diff-story.png): the tab says **Diff**, and the rows use the full width.
- **Should fix, [10-plan](previews/ship-a-feature/10-plan.png).** A new step says "New step for api. Enter saves. Esc cancels.", not "You're editing it." For all repos, it says "New step for every repo. Enter saves. Esc cancels."
- **Should fix, screens 2, 60, 101–103, 105, and in [Editor](previews/editor/README.md) 115.** In the compare card, draw a 1 px line in the `border` color around "Your guess" and around "What the Writer did", like [176-compare-states](previews/ship-a-feature/176-compare-states.png).

## Fix an error

- **Should fix, [18-debug](previews/fix-an-error/18-debug.png).** "One more time, with a blank", not "with a gap". A gap means "I don't know this". See [The skill dial](../docs/learning/model.md#the-skill-dial).

## Practice and learning sessions

- **Should fix, [17-practice](previews/practice-and-learning/17-practice.png).** The header says "3 ready", the same as the sidebar, not "3 due today". See [The Practice page](../docs/learning/practice.md#the-practice-page).
- **Should fix, [17-practice](previews/practice-and-learning/17-practice.png).** Rename the format "Coding gap" to "Coding exercise", and its prompt to "Fill the blank…".

## Build your own

- **Should fix, [13-arms](previews/build-your-own/13-arms.png).** Default arms set no model. Show "Your default".
- **Should fix, [14-loop-canvas](previews/build-your-own/14-loop-canvas.png).** Nodes say "Claude Code", with the model only when the loop sets one.

## Delegate to a bot

- **Must fix, [5-menu-bar](previews/delegate-to-a-bot/5-menu-bar.png).** Add **Stop all and quit** at the bottom. Add one practice item as a line; clicking it opens a flash round. Add "Update ready" when an update waits. See [0002](../docs/adrs/0002-process-model.md).
- **Should fix, [5-menu-bar](previews/delegate-to-a-bot/5-menu-bar.png).** "Claude wants to run…" names the arm and the agent.
- **Should fix, [22-schedules](previews/delegate-to-a-bot/22-schedules.png).** Add a run missed during sleep: "Ran at 08:14. The Mac was asleep at 03:00".
- **Should fix, [7-bots](previews/delegate-to-a-bot/7-bots.png).** Each bot shows its permission mode and "Sandbox". A bot that reads issues or email can't pick Auto review or Full access. Its report lists what tako blocked, with **Allow and run again**. See [0014](../docs/adrs/0014-trust-sandbox.md).
- **Should fix, [26-bots-empty](previews/onboarding/26-bots-empty.png).** "Morning inbox" needs an email MCP server. Say so on the idea.

## Editor

- **Should fix, [89-language-server-choice](previews/editor/89-language-server-choice.png), and in [Repos and settings](previews/repos-and-settings/README.md) 92.** Two choices of "Run the repo's own code" have new text, like [183-language-server-repo-program](previews/editor/183-language-server-repo-program.png):
    - **Never:** "No build scripts, proc macros, cargo check, or programs from the repo. The editor misses most Rust errors."
    - **In your folder:** "build.rs, proc macros, and programs from the repo on each load, and cargo check on save. They run with your rights."

## Repos and settings

- **Must fix, [29-agents-and-models](previews/repos-and-settings/29-agents-and-models.png).** No "% of your Claude plan". Show tokens per agent and per bot, like [235-token-use](previews/build-your-own/235-token-use.png).
- **Should fix, [29-agents-and-models](previews/repos-and-settings/29-agents-and-models.png).** Replace the placeholder "Edit only in its worktree". Add **Permission mode for sessions**: Accept edits, **Permission rules** with **Edit**, and **Permission mode for new bots**: Ask. See [0013](../docs/adrs/0013-permission-modes.md).
- **Should fix, [29-agents-and-models](previews/repos-and-settings/29-agents-and-models.png).** Replace the model per agent and the "Default agent" row with one **Default**: agent, model, effort.
- **Should fix, [29-agents-and-models](previews/repos-and-settings/29-agents-and-models.png).** Rename the permission mode "Auto" to **Auto review**.
- **Must fix, [32-dictation](previews/repos-and-settings/32-dictation.png).** Remove Whisper. Language picks from Parakeet's 25 languages. Parakeet shows its download states: not downloaded, downloading, ready.
- **Should fix, [24-knowledge-library](previews/repos-and-settings/24-knowledge-library.png).** Search by meaning starts off. The local model is **Qwen3-Embedding-0.6B**, not EmbeddingGemma. "Your own provider's API" shows a warning that files leave your Mac. See [0005](../docs/adrs/0005-storage-search.md).
- **Should fix, [28-general](previews/repos-and-settings/28-general.png).** "tako attach opens an arm in the agent's own CLI". Update channel stays: Stable or Beta.
- **Should fix, [33-privacy-and-data](previews/repos-and-settings/33-privacy-and-data.png).** Add **Disk encryption** (FileVault on or off) and a **Cloud** list of what leaves your Mac. Crash reports are stack traces; **Send** opens a GitHub issue draft.
- **Should fix, [30-loops-and-learning](previews/repos-and-settings/30-loops-and-learning.png).** Screens [252](previews/repos-and-settings/252-loops-and-learning-pictures.png) and [253](previews/repos-and-settings/253-loops-and-learning-states.png) take its place, with pictures in place of switches. They sit in [a file of their own](waiting/252-loops-and-learning.figcraft), because [#243](https://github.com/andresousadotpt/tako/pull/243) changes `mockups.figcraft` too. Once it's merged, copy both into `mockups.figcraft`, delete that file and its folder, and add them to the tables in the [README](README.md). See [#14](https://github.com/andresousadotpt/tako/issues/14).
- **Should fix, [9-repos](previews/repos-and-settings/9-repos.png).** Add the git host (GitHub, GitLab, or unknown, with `gh` or `glab` signed in), the base remote, the repo's MCP servers, and its trust state.
- **Should fix, [35-mcp-servers](previews/repos-and-settings/35-mcp-servers.png).** "Add with an agent", not "Ask an agent to add it". Repo servers show "Not trusted" until you trust the repo.
- **Must fix, [35-mcp-servers](previews/repos-and-settings/35-mcp-servers.png).** `sentry` reaches Codex through the MCP relay, so drop "Codex can't take sse servers, so Codex arms don't get it". `linear` holds a Keychain value, so **Add to an agent** is off, with the reason, not "Added". See [TDD 0007](../docs/tdds/0007-mcp.md#deliver).

## Onboarding

- **Should fix, [21-first-run](previews/onboarding/21-first-run.png).** "Claude Code · signed in", not "found Claude Code login".

## New screens

1. **Update waits.** "Update ready. Installs when 3 arms finish", with **Stop and update now**.
2. **Rate limit.** An arm paused: "Paused: Claude Code limit. Resumes at 14:00".
3. **No agent found.**
4. **Crash report consent** for "Ask each time".
5. **Bot setup:** permission mode, rules, MCP servers, trigger, and the webhook note "Needs your own tunnel".
6. **Token panel** per session and arm.
7. **About** window with the NVIDIA Parakeet credit.
8. **First run:** the macOS "background item added" notice, and FileVault off.
