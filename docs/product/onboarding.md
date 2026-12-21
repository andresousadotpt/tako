# Onboarding

The first time you open tako, a short tour shows you every feature. You can skip it at any time, and start it again later from the command palette or [Settings](settings.md#sections).

## First run

You see the whole UI right away: the sidebar, sessions, the brain map, bots, everything. tako doesn't ask you to write a first prompt before you can look around.

- tako finds your agent's login, skills, and `AGENTS.md`, and shows what it found in a small notice, not a gate.
- The notice asks how tako should look: **Light**, **Dark**, or **Same as macOS**. Same as macOS is picked until you choose. Change it later in [Settings](settings.md#general) or View › Appearance.
- The tour starts on top of the UI. Skip it, and you're in the app.

## How the tour works

- **Real, not a slideshow.** Each step uses your own repo, so you try the feature instead of reading about it.
- **One feature per step.** Short text, one thing to click or type.
- **Skippable.** Skip one step, or the whole tour. Skipped steps wait in a checklist.

## Steps

1. **Your repo in fog.** The [brain map](../learning/model.md#brain-map) starts dark and lights up as you work.
2. **Start a session.** One prompt, in one or more folders. See [Sessions](sessions.md).
3. **Pick a loop.** Auto picks one, or you choose. See [Pick a loop](../loops/README.md#pick-a-loop).
4. **Predict, then compare.** Make your first guess while the arms work.
5. **Arms.** See which arms run, and how to swap or turn one off. See [Arms](arms.md).
6. **Practice.** Answer your first practice item while you wait.
7. **Notes.** Save your first [note](../learning/notes.md).
8. **Bots and schedules.** Give a bot a small task. See [Bots](bots/README.md).
9. **Ask an agent.** Where to find the button when something fails. See [Ask an agent](workspace.md#ask-an-agent).
10. **The learning dial.** Pick Learn, Balanced, or Ship.

## Permissions

tako asks for a macOS permission the first time a feature needs it, never at first run.

| Permission    | Needed for                                 | How you give it                  |
| ------------- | ------------------------------------------ | -------------------------------- |
| Microphone    | [Dictation](settings.md#dictation)         | macOS asks: Allow or Don't Allow |
| Notifications | [Notifications](settings.md#notifications) | macOS asks: Allow or Don't Allow |

tako needs no Accessibility, Input Monitoring, Screen Recording, or Full Disk Access. For these, macOS shows no Allow button: you add the app to a list in System Settings yourself.

- **No list permissions.** Design features so they don't need one. The dictation key works only while tako is in front ([ADR 0007](../adrs/0007-dictation.md)), and the "Open from any app" key is a normal shortcut, not a media key.
- **If a feature needs one later,** tako opens the right pane in System Settings and shows a short animation of dragging tako into the list.
- **If you said Don't Allow,** macOS doesn't ask again. The feature shows **Open System Settings**, which opens the right pane.
