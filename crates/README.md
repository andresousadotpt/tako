# Crates

tako's Rust code. One cargo workspace, three programs ([ADR 0002](../docs/adrs/0002-process-model.md)), and two libraries.

| Folder                | Crate           | What it is                                                                                             |
| --------------------- | --------------- | ------------------------------------------------------------------------------------------------------ |
| [takod/](takod)       | `takod`         | The background daemon                                                                                  |
| [app/](app)           | `tako-app`      | The app: the UI, built with GPUI ([ADR 0001](../docs/adrs/0001-app-shell.md))                          |
| [cli/](cli)           | `tako`          | The `tako` CLI                                                                                         |
| [protocol/](protocol) | `tako-protocol` | What `takod`, the app, and the CLI send each other                                                     |
| [platform/](platform) | `tako-platform` | The platform layer: macOS-only parts, like starting at login ([ADR 0006](../docs/adrs/0006-system.md)) |

## Build

You need a Mac with Apple Silicon and the Xcode Command Line Tools. `rustup` installs the pinned Rust from `rust-toolchain.toml`.

```sh
cargo build --locked
make check
```

- **Target:** `aarch64-apple-darwin`, macOS 15 and later. See `.cargo/config.toml`.
- **Pinned versions:** GPUI `=0.3.0` and gpui-component `=1.0.0`, in the root `Cargo.toml`.
- **Shaders:** GPUI compiles its Metal shaders when the app starts (`runtime_shaders`). So the build needs no full Xcode.
- **`make check`** runs the Markdown check, then `cargo fmt --check`, `cargo clippy` with warnings as errors, `cargo test`, and `cargo deny check`. Install cargo-deny with `cargo install --locked cargo-deny`.
- **`make check-linux`** runs `cargo check` on `takod`, the CLI, and `tako-protocol` for `x86_64-unknown-linux-gnu`. It keeps them free of macOS-only calls, so a Linux port stays open ([ADR README › Goals](../docs/adrs/README.md#goals)). The app and `tako-platform` stay macOS-only. It adds the Linux target with `rustup` the first time.
- **Prettier** runs the Markdown check. `make` installs the version in `package-lock.json` with `npm ci`, so you need Node.
- **CI** runs the same checks on each PR with the `run-ci` label. See [.github/](../.github/README.md#pr-checks).
