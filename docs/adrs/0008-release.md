# 0008 Release and install

**Status:** Accepted · 2026-12-18

## Context

You install tako one of two ways:

- **Download:** a `.dmg` from the GitHub release. Open it and drag tako to Applications.
- **Homebrew:** a cask in [andresousadotpt/homebrew-tap](https://github.com/andresousadotpt/homebrew-tap).

```sh
brew install --cask andresousadotpt/tap/tako
```

Both must open with no Gatekeeper warning and update on their own. Gatekeeper is the macOS check that an app is signed and that Apple notarized it.

## Decision

Sign with a **Developer ID**, notarize with Apple, and ship one `.dmg` that both install paths use.

### What's in the app

`tako.app` holds all three programs from [0002](0002-process-model.md), the program and the engine that run models ([0022](0022-model-engine.md)), and the notifier app that posts notifications:

```text
tako.app/Contents/
├── MacOS/tako-app            the UI
├── MacOS/takod               the daemon
├── MacOS/tako                the CLI
├── MacOS/tako-model          runs the model for search by meaning
├── Frameworks/               ONNX Runtime, the engine tako-model loads
├── Helpers/tako Notifier.app the notifier: posts every notification
└── Library/LaunchAgents/     the plist that starts takod at login
```

- **Entitlements:** the app has `com.apple.security.device.audio-input` and an `NSMicrophoneUsageDescription`, so [dictation](0007-dictation.md) can use the microphone under the Hardened Runtime.
- **Never these entitlements:** `com.apple.security.get-task-allow`, `com.apple.security.cs.allow-dyld-environment-variables`, and `com.apple.security.cs.disable-library-validation`. Each lets other code into the app, so `takod` refuses its terminals ([TDD 0016](../tdds/0016-terminal.md#the-app-check)).
- **Signing:** sign ONNX Runtime and `tako Notifier.app` first, then the outer app. No `--deep`. All use the Hardened Runtime and are notarized together.
- **Runs on** macOS 15 and later, Apple Silicon only. `SMAppService` needs macOS 13, so 15 leaves room.

### Release steps

A git tag `vX.Y.Z` starts a GitHub Actions job on a macOS runner. [0011](0011-ci-security.md) says how it keeps the secrets safe.

1. Build the three programs, `tako-model`, and `tako-notifier` for Apple Silicon, with `--locked` and the team ID in `TAKO_TEAM_ID`. Without the ID, terminals stay off ([TDD 0016](../tdds/0016-terminal.md#the-app-check)). The ID is public, and this job holds no secrets.
2. Sign each one with the Developer ID and the Hardened Runtime, in a second job that holds the secrets.
3. Zip the app and send it to Apple with `notarytool`. When Apple approves it, staple the approval (the ticket) to the app, so it opens offline too.
4. Build the `.dmg` with `create-dmg`: the app plus a link to Applications.
5. Sign, notarize, and staple the `.dmg` too.
6. Upload `tako-X.Y.Z.dmg` and the debug symbols (`tako-X.Y.Z-dSYMs.zip`) to the GitHub release. The symbols turn a crash's stack trace back into function names ([0006](0006-system.md)).
7. Sign the update with Sparkle's key and add it to the appcast, the feed Sparkle reads.
8. Push a commit to the tap that sets the new `version` and `sha256` in `Casks/tako.rb`.

### The cask

```ruby
cask "tako" do
  version "X.Y.Z"
  sha256 "..."

  url "https://github.com/andresousadotpt/tako/releases/download/v#{version}/tako-#{version}.dmg"
  name "tako"
  desc "Desktop workspace for coding agents"
  homepage "https://github.com/andresousadotpt/tako"

  auto_updates true
  depends_on arch: :arm64

  app "tako.app"
  binary "#{appdir}/tako.app/Contents/MacOS/tako"

  uninstall quit:      "io.github.andresousadotpt.tako",
            launchctl: "io.github.andresousadotpt.tako.takod"

  zap trash: [
    "~/Library/Caches/tako",
    "~/Library/Logs/tako",
    "~/Library/Caches/io.github.andresousadotpt.tako",
    "~/Library/Preferences/io.github.andresousadotpt.tako.plist",
  ]
end
```

- `auto_updates true`: Sparkle updates the app, so `brew upgrade` leaves it alone.
- `binary` puts the `tako` CLI on your `PATH`. The `.dmg` install gets the same from the menu: **Install CLI** links `/usr/local/bin/tako`, after an admin prompt. VS Code's "Install 'code' command" works the same way.
- `zap` removes the index cache, `~/Library/Caches/tako` ([0005](0005-storage-search.md)), `takod`'s logs in `~/Library/Logs/tako`, and the cache macOS and Sparkle keep under the bundle ID. It never deletes `~/.tako`. Your notes, learner model, and bot memory are yours, even after you uninstall.
- `uninstall` quits the app and stops `takod`.

### Names

| What              | Name                                      |
| ----------------- | ----------------------------------------- |
| Bundle ID         | `io.github.andresousadotpt.tako`          |
| Notifier          | `io.github.andresousadotpt.tako.notifier` |
| LaunchAgent label | `io.github.andresousadotpt.tako.takod`    |

tako has no domain of its own. A bundle ID is reverse DNS, and it must never change after the first release: macOS ties notification access and settings to it. `andresousadotpt.github.io` is the owner's GitHub Pages name, so the owner already controls it and it can't expire like a bought domain.

### Updates

**Sparkle 2** checks the appcast and installs signed updates. It never stops running work: it waits until no arm or bot runs. See [0002](0002-process-model.md#updates).

- **Channels:** one appcast. A beta build has `<sparkle:channel>beta</sparkle:channel>`. In Settings you pick **Stable** or **Beta**, and the app passes it to Sparkle with `allowedChannels(for:)`. Beta users still get every stable build.

### Release checks

Some things need a signed build, a real agent, or a real `gh` or `glab` login, so CI can't test them. Before each release, the owner installs the signed `.dmg` in `/Applications` and checks:

1. With the app closed, `takod` opens `tako Notifier.app` and a notification shows ([0002](0002-process-model.md)).
2. System Settings › Notifications lists the notifier as "tako", with tako's icon.
3. Start, key to screen, and scrolling meet the [speed budget](README.md#speed-budget).
4. Every shipped agent profile runs as a bot, in tako's sandbox or its own. A profile that fails keeps its last working version ([0014](0014-trust-sandbox.md#release-check)).
5. Dictation on a set of clips full of technical words. Note how many words it gets wrong ([0007](0007-dictation.md)).
6. A signed build stores a token through `takod`, and no Keychain access prompt shows ([0006](0006-system.md)).
7. `make test-agents` passes with real agents, signed in. It checks that `tako attach` finds the session for each shipped agent profile ([0003](0003-agents.md#consequences)).
8. `make test-hosts` and `make test-hosts-write` pass with a real `gh`, signed in ([0009](0009-git-hosts.md#consequences)). GitLab has no such check yet.
9. After you log out and in, `takod` runs before you open the app. Cmd+Q quits the app and leaves `takod` running. **Stop all and quit** stops `takod`, then the app ([0002](0002-process-model.md)).

If any check but 5 fails, the release waits. Check 5 records how often dictation misses, and blocks nothing.

## Options

| Option                               | Verdict                                                                                                                                                                                                                                                                                                                                                        |
| ------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Developer ID + notarization**      | **Chosen.** No warning on first open, on both install paths                                                                                                                                                                                                                                                                                                    |
| Ship before we have an Apple account | No: a Developer ID needs the paid account, so the build would only be ad-hoc signed. The `.dmg` needs System Settings › Privacy & Security › Open Anyway. The cask must clear the quarantine flag, which Homebrew is moving away from. macOS may treat each update as a new app, so it asks again for Keychain, notification, and other access `[AI INFERRED]` |
| One appcast per channel              | No: Sparkle's channels do it in one feed                                                                                                                                                                                                                                                                                                                       |
| The official `homebrew/cask` repo    | Later. Since September 2026 it disables casks that fail Gatekeeper, and it wants apps to be well known first                                                                                                                                                                                                                                                   |
| Mac App Store                        | No: its sandbox blocks running agents, PTYs, and a LaunchAgent the way tako needs                                                                                                                                                                                                                                                                              |
| cargo-dist for everything            | No: its macOS signing is still experimental. Fine for a CLI, not for the app                                                                                                                                                                                                                                                                                   |

## Consequences

- **Cost:** the Apple Developer Program costs $99 a year.
- **Cost:** notarizing adds a few minutes to each release.
- **Good:** one `.dmg` for both paths, so the download and the cask always match.

## Changes

- **2026-12-23:** @andresousadotpt decided to join the Apple Developer Program before the first release. So every release is signed with the Developer ID and notarized, as this ADR says. A plan from 2026-12-19 to ship self-signed builds first is dropped: `takod` keeps terminals off in a build with no team ID ([TDD 0016](../tdds/0016-terminal.md#the-app-check)).

## Sources

Read on 2026-12-18, unless the link has its own date.

- Notarizing macOS software: https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution
- Sequoia removes the Control-click override: https://developer.apple.com/news/?id=saqachfa
- Homebrew disables casks that fail Gatekeeper: https://github.com/orgs/Homebrew/discussions/6482
- Cask reference: https://docs.brew.sh/Cask-Cookbook
- Sparkle sandboxing and signing: https://www.sparkle-project.org/documentation/sandboxing
- Sparkle channels: https://sparkle-project.org/documentation/publishing/
- SMAppService, macOS 13 and later: https://developer.apple.com/documentation/servicemanagement/smappservice
- Microphone entitlement: https://developer.apple.com/documentation/bundleresources/entitlements/com.apple.security.device.audio-input
- A release runbook with notarization and Sparkle: https://raw.githubusercontent.com/steipete/CodexBar/main/docs/RELEASING.md
- cargo-dist 0.30: https://axodotdev.github.io/cargo-dist/changelog/v0.30.0
