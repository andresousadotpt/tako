# 0021 Self-signed builds until the Apple account

**Status:** Accepted · 2026-12-19

## Context

[0008](0008-release.md) signs every release with a Developer ID and notarizes it with Apple. A Developer ID needs the Apple Developer Program, which costs $99 a year. tako ships its first builds before the owner joins it.

What limits the choice:

- **Gatekeeper.** Since macOS 15, you can't Control-click to open an app that Apple didn't notarize. You go to System Settings › Privacy & Security and allow it there.
- **Homebrew.** Homebrew 5.0 deprecated `--no-quarantine`. It disables casks that fail Gatekeeper, but only in the official `homebrew/cask` repo. It doesn't check signing in other taps, like ours.
- **Sparkle.** Sparkle 2 accepts an update when its EdDSA signature is valid, or when its code signature matches the installed app. So you can change the signing certificate in one update, if the EdDSA key stays the same.
- **The app's identity.** macOS ties Keychain access and privacy permissions to the code signature. A new certificate makes tako look like a new app, once `[AI INFERRED]`.

## Decision

Sign releases with **one self-signed certificate** until the owner joins the Apple Developer Program. Then switch to the Developer ID from [0008](0008-release.md) in one update.

### Until the Apple account

- **One certificate for every build.** A self-signed code signing certificate, valid for 10 years. Never ad-hoc signing (`codesign -s -`): it ties the signature to one build, so each update would look like a new app.
- **Back up its private key** offline. If you lose it, the next build looks like a new app.
- **No notarization.** The release steps in [0008](0008-release.md#release-steps) skip `notarytool` and stapling.
- **No Hardened Runtime.** Notarization needs it, and nothing else does. With it on, library validation may block Sparkle, because a self-signed certificate has no team ID `[AI INFERRED]`.
- **First open.** You open tako once from System Settings › Privacy & Security. The `.dmg` and the cask both need this. The cask gets a `caveats` note that says so. It doesn't clear the quarantine flag.
- **Updates.** Sparkle checks the EdDSA signature as in [0008](0008-release.md#updates).
- **Four release secrets.** The certificate, its `.p12` password, the Sparkle key, and the tap's GitHub App key. The App Store Connect API key waits for the Apple account ([0011](0011-ci-security.md)).

Everything else in [0008](0008-release.md) stays: the bundle, the names, the cask, the appcast, and the release checks.

### The switch to Developer ID

1. Join the Apple Developer Program. Add the Developer ID certificate and the App Store Connect API key to the `release` environment.
2. Turn on the Hardened Runtime and notarization, as in [0008](0008-release.md).
3. Ship it as a normal Sparkle update, signed with the **same EdDSA key**. Never change the EdDSA key and the certificate in the same update.
4. The release notes say what to expect: macOS may ask again for the microphone, notifications, and Keychain access, and may show a new login item alert.
5. Remove the self-signed certificate from the `release` environment.

## Options

| Option                                  | Verdict                                                                                               |
| --------------------------------------- | ----------------------------------------------------------------------------------------------------- |
| **Self-signed now, Developer ID later** | **Chosen.** Ships now for $0. Each user grants access again once, at the switch                       |
| Wait for the Apple account to ship      | No: no one can try tako until the owner pays                                                          |
| Ad-hoc signing now                      | No: each build looks like a new app, so macOS asks for Keychain and privacy access after every update |
| Clear the quarantine flag in the cask   | No: Homebrew deprecated `--no-quarantine` to stop casks from getting around Gatekeeper                |
| Join the Apple Developer Program now    | No: the owner's choice, for cost                                                                      |

## Consequences

- **Good:** tako ships and updates before the owner pays for the Apple account.
- **Good:** the release job, the cask, and Sparkle are the same in both stages. Only the signing step changes.
- **Cost:** every new user must allow tako in System Settings once. Some will stop there.
- **Cost:** at the switch, each user grants access again once.
- **Risk:** the certificate's private key leaks. Anyone can then sign an app as tako's self-signed identity. Sparkle still refuses an update without a valid EdDSA signature. Fix: make a new certificate. Users grant access again once.
- **Risk:** Sparkle treats a self-signed app differently from what its code says. Fix: the switch update is a release check on a copy installed from a self-signed `.dmg`.

## Open

- Does `SMAppService` register `takod` when the app is self-signed? Check on the first self-signed build.
- Does Gatekeeper block a Sparkle update of a self-signed app, or only the first download?
- Which access does macOS ask for again at the switch? Note it on the switch update, for the release notes.

## Sources

Read on 2026-12-19.

- Sparkle 2 accepts an update when either check passes: https://github.com/sparkle-project/Sparkle/blob/2.x/Sparkle/SUUpdateValidator.m
- Sparkle key rotation, "either … but not both": https://sparkle-project.org/documentation/
- Homebrew 5.0, `--no-quarantine` deprecated (November 12, 2025): https://brew.sh/2025/11/12/homebrew-5.0.0/
- Homebrew 6.0, Gatekeeper casks disabled in September 2026 (June 11, 2026): https://brew.sh/2026/06/11/homebrew-6.0.0/
- Homebrew doesn't check signing in other taps: https://github.com/orgs/Homebrew/discussions/6482
- Sequoia removes the Control-click override (August 6, 2024): https://developer.apple.com/news/?id=saqachfa
- Code signing requirements: https://developer.apple.com/documentation/technotes/tn3127-inside-code-signing-requirements
