# 0034 The menu bar item

**Status:** Done · 2027-01-02

## Context

tako works for you while you use another app. This TDD plans the menu of the [menu bar item](../product/workspace.md#menu-bar): what needs you, what works, and one practice item ([#69](https://github.com/andresousadotpt/tako/issues/69)).

The item is there already, with **Open tako** and **Stop all and quit**. It follows [ADR 0002](../adrs/0002-process-model.md) (the app owns it) and [ADR 0006](../adrs/0006-system.md) (`tray-icon` and `muda`, a plain menu with no popover).

[Screen 278](../../design/previews/delegate-to-a-bot/278-menu-bar.png) shows the menu. It takes the place of the card in [screen 5](../../design/previews/delegate-to-a-bot/5-menu-bar.png), which macOS can't draw as a menu. [Screen 279](../../design/previews/repos-and-settings/279-menu-bar-practice.png) shows the setting's row.

## Goals

- You see what needs you without opening tako.
- A click opens tako on the thing you clicked, also with its window closed.
- The menu costs nothing while nothing changes: no timer, and no drawing.

## Non-goals

- **A panel with buttons and cards.** Apple says to show a menu, not a popover. ADR 0006 decided the same.
- **A list of finished sessions.** They don't wait for you, and tako doesn't know which ones you read. The sidebar has them.
- **The "Update ready" line.** Its place is in the mockup. It comes with updates (#20).
- **Linux.** It comes with the Linux app.

## Design

```text
sessions, bots, schedules, practice item
        │ one of them changes
        ▼
menu model: plain lines ── same as before? ── yes ─▶ nothing
        │ no
        ▼
tray: muda menu and the dots ── a click ─▶ tako opens that place
```

### What the menu shows

| Part               | Lines                                                                                                    | A click opens                |
| ------------------ | -------------------------------------------------------------------------------------------------------- | ---------------------------- |
| **Needs you**      | A permission, a session that waits, a stuck, failed, or paused bot, and a failed schedule you didn't see | The session, bot, or its run |
| **Working**        | Each session and bot that works, with the same words as in the sidebar                                   | The session or bot           |
| **While you wait** | One practice item, while the arms of a session work                                                      | A flash round with that item |
| **Update ready**   | When an update waits                                                                                     | tako                         |
| The end            | **Open tako**, with your shortcut, and **Stop all and quit**                                             | tako, or nothing             |

- **The order in Needs you:** permissions first, since an agent stands still. Then sessions, bots, and schedules, each in the order of its own list.
- **At most five lines** in each of the first two parts. Then "2 more…", which opens tako.
- **A permission names the arm, the agent, and the command:** "Writer (Claude Code) wants to run pnpm test sync".
- **A line is plain text** with at most 60 characters, no control codes, and no secrets. It uses the texts that the sidebar has already.
- **With no line in the first two parts,** the menu says "Nothing runs".

### The icon

tako's logo, and one dot for each session or bot that works, up to five. An orange dot after them says that something needs you. The dots are the item's title, so they follow the color of the menu bar.

### The practice item

- **It follows the rules of a flash round:** the same items, never a new one, and at most 20 a day ([TDD 0026](0026-flash-rounds.md#which-items-fit)). The app gets it with `practice.quick_item`.
- **A click** opens tako on a session whose arms work, and a round of that one item starts. If the session asks you something first, the round waits behind the question, as always.
- **It isn't an offer,** so it doesn't start the hour between two offers.
- **The setting** is **Practice in the menu bar**, `menu_bar_practice` in `settings.yaml`. It's on by default.

### Parts

| Part                           | Its job                                                                                        |
| ------------------------------ | ---------------------------------------------------------------------------------------------- |
| `menu_bar/model.rs`            | Turns sessions, bots, schedules, and the item into lines and dots. No macOS, no drawing        |
| `menu_bar/source.rs`           | Reads the lists from `takod` when one changes. It works with the window closed                 |
| `menu_bar/draw.rs`             | Makes the `muda` menu from the model: headers, dots, and the gray text on the right            |
| `menu_bar/click.rs`            | Opens the place of a line, with the same code as a click on a [notification](0033-notifier.md) |
| `menu_bar/setting.rs`          | Reads `menu_bar_practice`                                                                      |
| `menu_text` in `tako-platform` | The text of a line for AppKit: its dot, its title, and the gray text at the right              |

- **No new message.** The app has `bot.changed`, `schedule.changed`, and the events of each session.
- **The app makes a new menu only when the model changed,** and at most once a second.
- **The app reads each open session once,** since `session.list` doesn't say what its arms do. After that, events keep it up to date.
- **An open menu stays as it is.** macOS shows the new one the next time you open it. If the thing you click is gone by then, tako opens its page.

### Errors

| What fails                         | What happens                                                     |
| ---------------------------------- | ---------------------------------------------------------------- |
| No connection to `takod`           | "tako isn't connected", **Open tako**, and **Stop all and quit** |
| The practice item can't load       | No **While you wait** part. The log says why                     |
| macOS can't make the menu bar item | One line in the log, as today                                    |

## Options

| Option                                      | Verdict                                                                                                        |
| ------------------------------------------- | -------------------------------------------------------------------------------------------------------------- |
| **A: a click opens the session**            | **Chosen.** You see the whole command, its mode, and why, before you answer. A notification works the same way |
| B: **Allow once** and **Deny** in a submenu | No: faster, but a menu cuts a long command. tako would show the two only when the whole command fits           |
| A popover like screen 5                     | No: `muda` draws only menus, and Apple says not to                                                             |
| The gray text after the title, in one color | No: harder to read. AppKit takes a title with colors and a tab stop, and `muda` passes it on                   |
| Read the lists each time you open the menu  | No: the answer comes after macOS drew the menu                                                                 |

## Checks

- **Speed:** the model for 200 sessions and 20 bots takes under 1 ms. It took 0.34 ms in a debug build on 2027-01-02. Nothing runs while nothing changes.
- **Security and privacy:** the menu starts and allows nothing. **Stop all and quit** is its only action. Anyone who sees your screen can read an open menu, like the sidebar.
- **Tests:**
    - **Unit:** each line, the order, the limit of five, the cut text, the dots, and "the same as before".
    - **UI:** a click on each kind of line opens its place, with the window open and closed. The setting takes the practice line away. No timer is left.
    - **End to end:** a real `takod` with a failed bot gives the line. **Stop all and quit** leaves no arm, bot, or `takod`.
    - **What no test can cover:** how macOS draws the menu. You look at it once, next to screen 278.

## Plan

1. **The model and its source,** and the menu with **Needs you** and **Working**. Done.
2. **Clicks** that open each place. Done.
3. **The dots** next to the icon. Done.
4. **The practice item** and its setting. Done.
5. **A side-by-side check** against screen 278, in light and dark. Done for the lines and the dots, drawn without a menu.

## Open

Nothing.

What @andresousadotpt decided on 2027-01-02:

- **[Screen 278](../../design/previews/delegate-to-a-bot/278-menu-bar.png)** shows how the menu looks.
- **A click on a permission opens the session.** You answer there, not in the menu.
- **[Screen 279](../../design/previews/repos-and-settings/279-menu-bar-practice.png)** shows the row in Settings.

## Sources

Read on 2027-01-02.

- "Display a menu — not a popover — when people click your menu bar extra": https://developer.apple.com/design/human-interface-guidelines/the-menu-bar
- Section headers, from macOS 14: https://developer.apple.com/documentation/appkit/nsmenuitem/sectionheader(title:)
- A title with colors: https://developer.apple.com/documentation/appkit/nsmenuitem/attributedtitle
- `muda` 0.22.3 has section headers, icons, and attributed titles: https://docs.rs/muda/0.22.3/muda/
- `tray-icon` 0.28.0 sets a menu and an attributed title, and lends macOS the menu only while it's open: https://docs.rs/tray-icon/0.28.0/tray_icon/struct.TrayIcon.html
