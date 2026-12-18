# 0006 Secrets, notifications, keys, and crashes

**Status:** Accepted · 2026-12-18

## Context

tako needs a few things from the OS:

- a safe place for [integration](../product/integrations.md) tokens and API keys,
- secrets removed from [Ask an agent](../product/workspace.md#ask-an-agent) messages and bot [episodes](../product/bots/memory.md#three-layers),
- a menu bar item and notifications,
- the right ⌘ key for [dictation](0007-dictation.md). GPUI can't tell right ⌘ from left: its `Modifiers` holds only true or false per key, with no key code,
- crash reports and tracing.

## Decision

Each macOS-only part sits behind a small platform layer. Each one already has a Linux path.

| Part             | macOS                                                                                                                                                                 | Linux later                     |
| ---------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------- |
| Secrets          | **macOS Keychain** through `keyring-core` and `apple-native-keyring-store`. Only `takod` reads and writes it. The app asks `takod` over the socket                    | Secret Service, same core crate |
| Redaction        | gitleaks rules: keyword pre-filter (`aho-corasick`), then `RegexSet`, then an entropy check. Also replace values tako holds in the Keychain                           | Same                            |
| Notifications    | `UNUserNotificationCenter`, posted by `tako Notifier.app`, a helper app that `takod` opens. See [0002](0002-process-model.md)                                         | D-Bus through `notify-rust`     |
| Menu bar, hotkey | `tray-icon`, `muda`, and `global-hotkey` in the app. The app owns the menu bar item, so it goes away when you quit. See [0002](0002-process-model.md)                 | Same crates                     |
| Dictation key    | A local `NSEvent` monitor for `flagsChanged` in the app. Key code 54 is right ⌘. A local monitor sees only tako's own events, so it needs no permission               | The `Super_R` key               |
| Crashes          | A stack trace only, no memory dump, in `~/.tako/crashes`. The redaction rules scrub it. **Send** opens a GitHub issue draft with the text. Nothing uploads on its own | Same                            |
| Tracing          | `tracing` everywhere. The Tracy profiler in dev builds. Markers for Apple's Instruments                                                                               | Tracy                           |

- **One Keychain owner.** When two programs share Keychain items, macOS asks for access each time the other one reads. Sharing needs a Keychain access group and a provisioning profile. With only `takod`, neither is needed.
- **Practice in the menu bar.** The menu shows one practice item as a line of text. Click it to open a flash round in the app. `muda` draws plain menus, so there's no popover.
- **Data at rest.** tako doesn't encrypt `~/.tako`. It relies on FileVault, and warns on first run if FileVault is off. Bot episodes go through the redaction rules before tako writes them.

## Options

| Option                                      | Verdict                                                                                 |
| ------------------------------------------- | --------------------------------------------------------------------------------------- |
| **`keyring-core` + one store crate per OS** | **Chosen.** Keychain on macOS, Secret Service on Linux                                  |
| `security-framework` alone for the Keychain | No: only needed for access-control flags. `keyring-core` covers the rest, and Linux too |
| Keychain in both the app and `takod`        | No: access prompts, and a shared access group needs a provisioning profile              |
| `notify-rust` on macOS                      | No: uses Apple's old notification API by default                                        |
| A patched GPUI for right ⌘                  | No: a fork to keep up to date. A local monitor is a few lines in the platform layer     |
| Minidumps, sent to Sentry                   | No: dumps hold process memory, which can hold tokens                                    |
| Encrypt `~/.tako` ourselves                 | No: FileVault already does it, and your notes stay plain files you can read             |

## Consequences

- **Good:** secrets use the Keychain macOS already has, with one owner.
- **Good:** crash reports never hold memory, and never leave your Mac unless you send them.
- **Cost:** notifications need the signed app bundle. See [0008](0008-release.md).
- **Cost:** a stack trace tells less than a minidump. Some crashes will be harder to fix.
- **Risk:** the dictation key reads macOS events outside GPUI. If GPUI adds left and right modifiers later, drop the monitor.

## Sources

Read on 2026-12-18.

- keyring 4.2.0, which moved the stores to their own crates: https://crates.io/crates/keyring
- keyring-core: https://crates.io/crates/keyring-core
- apple-native-keyring-store 1.0.3: https://crates.io/crates/apple-native-keyring-store
- GPUI `Modifiers`, commit `edf25d5c`: https://github.com/zed-industries/gpui
- Local event monitors: https://developer.apple.com/documentation/appkit/nsevent/addlocalmonitorforevents(matching:handler:)
- tray-icon: https://docs.rs/tray-icon
- Sentry native crashes: https://docs.sentry.io/platforms/rust/native-crash-reporting/
