# Crates

tako's Rust code. One cargo workspace, three programs ([ADR 0002](../docs/adrs/0002-process-model.md)), three libraries, and two test crates ([TDD 0004](../docs/tdds/0004-tests.md#parts)).

| Folder                      | Crate              | What it is                                                                                                  |
| --------------------------- | ------------------ | ----------------------------------------------------------------------------------------------------------- |
| [takod/](takod)             | `takod`            | The background daemon. A library with a thin `main`, on tokio ([TDD 0002](../docs/tdds/0002-takod.md))      |
| [app/](app)                 | `tako-app`         | The app: the UI, built with GPUI ([ADR 0001](../docs/adrs/0001-app-shell.md))                               |
| [cli/](cli)                 | `tako`             | The `tako` CLI                                                                                              |
| [protocol/](protocol)       | `tako-protocol`    | What `takod`, the app, and the CLI send each other: messages, method names, error codes, and a small client |
| [platform/](platform)       | `tako-platform`    | The platform layer: macOS-only parts, like starting at login ([ADR 0006](../docs/adrs/0006-system.md))      |
| [redact/](redact)           | `tako-redact`      | Redaction: one `redact` function that removes secrets from text                                             |
| [testkit/](testkit)         | `tako-testkit`     | Test helpers: `TempHome`, `MemorySecretStore`, and sample tokens built at run time                          |
| [integration/](integration) | `tako-integration` | The socket tests. Each runs `takod` in the test process on a temp home, and connects with the real client   |

## takod

`takod::run(config)` runs the daemon until a client calls `takod.stop_all` or `takod.quit_when_idle`. The `main` reads the tako home from `TAKO_HOME`, or uses `~/.tako`.

| Module       | Job                                                                                                    |
| ------------ | ------------------------------------------------------------------------------------------------------ |
| `serve`      | Set up the home, take the lock, create the layout, bind the socket, and accept connections             |
| `start`      | The home folder `0700`, the lock `takod.lock`, the socket `takod.sock` `0600`                          |
| `peer`       | The peer check: refuse a connection from another user ID                                               |
| `connection` | One connection: read lines, check the hello, answer each method                                        |
| `daemon`     | What all connections share: sessions, clients, the drain, and the stop                                 |
| `clients`    | Each client that said hello. Notifications and `app.*` requests go to apps                             |
| `sessions`   | Open sessions, newest first, and the folder check for `session.open`                                   |
| `framing`    | Read one line, with the 8 MiB limit                                                                    |
| `params`     | Read one param, and name it in the `-32602` error                                                      |
| `secrets`    | `secret.set`, `secret.check`, and `secret.delete`, on a blocking thread                                |
| `layout`     | The folders and files of `~/.tako` that are missing. Never overwrites a file                           |
| `atomic`     | Write a file atomically: a temp file in the same folder, synced, then renamed or linked                |
| `yaml`       | The YAML loader: the frontmatter split, `serde-saphyr` with budgets, and errors with line and column   |
| `settings`   | The settings store: read `settings.yaml`, list the changed keys, and write one key with `yaml-edit`    |
| `watcher`    | Watch `~/.tako` with `notify`, debounced 250 ms, and report changes to `settings.yaml`                 |
| `storage`    | Start the watcher and the FileVault check. Answer `settings.*`, `repo.identify`, and `filevault.check` |
| `repo_id`    | Turn a folder into its repo ID from the git remote, with `gix-url`                                     |
| `filevault`  | Run `fdesetup status` behind the `DiskEncryption` trait, so tests pass a fixed state                   |

## Secrets

Only `takod` uses the secret store ([ADR 0006](../docs/adrs/0006-system.md)). Its config holds an `Arc<dyn SecretStore>`.

| Store               | Where                       | Used by                                                                  |
| ------------------- | --------------------------- | ------------------------------------------------------------------------ |
| `KeychainStore`     | `tako-platform`, macOS only | The real `takod`. Items use the service `io.github.andresousadotpt.tako` |
| `NoStore`           | `tako-platform`             | The default in `Config::new`, and Linux. Every call gets `-32006`        |
| `MemorySecretStore` | `tako-testkit`              | Tests. It can fail the next call, and counts value reads                 |

No test touches the real Keychain. A signed build checks that no access prompt shows ([release check](../docs/adrs/0008-release.md#release-checks) 6).

## Redaction

`tako_redact::redact(text, known_values)` returns the text with each secret replaced by `[REDACTED]`. It is the one redaction function for crash reports, Ask an agent, and bot episodes. `known_values` holds every value in the secret store: `tako_platform::secrets::values(store)`.

1. **Keywords.** An `aho-corasick` search finds each rule's keywords. Text with none skips the regexes.
2. **Regexes.** A `RegexSet` finds the rules that match.
3. **Entropy.** A match below the rule's entropy, or on an allowlist, stays.
4. **Store values.** Every known value is replaced, rule or not.

The rules come from gitleaks. See [redact/rules/](redact/rules/README.md) for the version and how to update them.

## Golden files

[protocol/tests/golden/](protocol/tests/golden) holds one JSON file per protocol message, with its keys sorted. `snapshot.txt` records `PROTOCOL` and a hash of every message. When you change a message:

1. Bump `PROTOCOL` in `protocol/src/lib.rs`.
2. Run `UPDATE_GOLDEN=1 cargo test -p tako-protocol --test golden` to rewrite the files.

If a message changes and `PROTOCOL` doesn't, the test fails.

## Build

You need a Mac with Apple Silicon and the Xcode Command Line Tools. `rustup` installs the pinned Rust from `rust-toolchain.toml`.

```sh
cargo build --locked
make check
```

- **Target:** `aarch64-apple-darwin`, macOS 15 and later. See `.cargo/config.toml`.
- **Pinned versions:** GPUI `=0.3.0`, gpui-component `=1.0.0`, and yaml-edit `=0.3.6`, in the root `Cargo.toml`.
- **Shaders:** GPUI compiles its Metal shaders when the app starts (`runtime_shaders`). So the build needs no full Xcode.
- **`make check`** runs the Markdown check, then `cargo fmt --check`, `cargo clippy` with warnings as errors, `cargo test`, and `cargo deny check`. Install cargo-deny with `cargo install --locked cargo-deny`.
- **`make check-linux`** runs `cargo check` on `takod`, the CLI, `tako-protocol`, `tako-platform`, and `tako-redact` for `x86_64-unknown-linux-gnu`. It keeps them free of macOS-only calls, so a Linux port stays open ([ADR README › Goals](../docs/adrs/README.md#goals)). `tako-platform` puts its macOS-only parts behind `cfg(target_os = "macos")`. The app stays macOS-only. It adds the Linux target with `rustup` the first time.
- **Prettier** runs the Markdown check. `make` installs the version in `package-lock.json` with `npm ci`, so you need Node.
- **CI** runs the same checks on each PR with the `run-ci` label. See [.github/](../.github/README.md#pr-checks).
