# 0015 License: MIT

**Status:** Accepted · 2026-12-18

## Context

tako needs a license before anyone can use or build on the code. What limits the choice:

- **What tako uses.** GPUI 0.3.0 is Apache-2.0 and lives in its own repo, outside Zed's GPL code ([0001](0001-app-shell.md)). gpui-component 1.0.0 is Apache-2.0, and its Lucide icons are ISC. Their dependency tree has two crates under a copyleft license, both MPL-2.0. `cbindgen` is a build tool that `gpui_platform_apple` runs at build time, so it isn't in the app. `option-ext` is in the app: GPUI's `font-kit` feature needs it, and without that feature GPUI draws no text on macOS. The Parakeet model is CC-BY-4.0 and needs credit ([0007](0007-dictation.md)). We already turned down Zed's editor because it's GPL ([0004](0004-code-views.md)).
- **Open standards.** tako works with any agent and reads open formats. Anyone should be free to reuse its parts.

## Decision

tako's code is under the **MIT License**. The text is in [LICENSE](../../LICENSE).

- Third-party code and models keep their own licenses. tako lists them, with credits, in its About window.
- `cargo deny` checks that every crate's license allows MIT distribution ([0011](0011-ci-security.md)). GPUI and gpui-component need this allow list. Run it again as crates are added:

```toml
[licenses]
allow = ["MIT", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "0BSD", "ISC", "Zlib", "Unicode-3.0", "BSL-1.0", "CC0-1.0"]
```

- ISC is on the list for the MCP relay's TLS: `rustls-webpki`, `untrusted`, and `aws-lc-rs` use it. Its terms match MIT.

- Two exceptions may be MPL-2.0. `deny.toml` allows MPL-2.0 for these crates alone:
    - `cbindgen`. It only runs at build time, so none of its code ships.
    - `option-ext`. It ships in the app, unchanged. MPL-2.0 covers only its own files, so tako stays MIT. tako credits it in the About window, with a link to its source.
- Apache-2.0 crates need their license text and NOTICE files in the app. tako ships them with the About window credits, and credits Lucide there too.
- Bundled fonts may be OFL-1.1: Inter and JetBrains Mono ([TDD 0009](../tdds/0009-theme.md#fonts)). OFL-1.1 lets you bundle a font with any software, if each copy holds its copyright notice and license. tako ships each license file in `assets/fonts/`, credits each font in the About window, and doesn't change the fonts. Added on 2026-12-21.

## Options

| Option      | Verdict                                                                               |
| ----------- | ------------------------------------------------------------------------------------- |
| **MIT**     | **Chosen.** Short, well known, and lets anyone reuse tako. The user picked it         |
| Apache-2.0  | No: adds a patent grant and notice rules. More than tako needs                        |
| GPL or AGPL | No: anyone who ships a changed tako must share their changes. Some teams can't use it |

## Consequences

- **Good:** anyone can use, change, and ship tako, even in closed products.
- **Cost:** someone can ship a closed fork of tako.
- **Rule:** every dependency must have a license that allows MIT distribution. GPL code can't go in.

## Sources

Read on 2026-12-18.

- MIT License text: https://opensource.org/license/mit
- gpui 0.3.0, Apache-2.0: https://github.com/zed-industries/gpui
- gpui-component 1.0.0, Apache-2.0: https://github.com/longbridge/gpui-kit
- Checked with cargo-deny 0.20.2 on aarch64-apple-darwin
