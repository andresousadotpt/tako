# Contributing

How to build tako and get a PR merged. The rules for the repo are in [AGENTS.md](AGENTS.md). They apply to people and agents alike.

## What you need

- A Mac with Apple Silicon, macOS 15 or later, and the Xcode Command Line Tools.
- [rustup](https://rustup.rs). It installs the pinned Rust from `rust-toolchain.toml` the first time you run `cargo`.
- [Node](https://nodejs.org), for Prettier and the docs site. `make` installs the pinned version with `npm ci`.
- cargo-deny: `cargo install --locked cargo-deny`.

## Build and check

```sh
cargo build --locked
make check
make test-e2e
make fmt
```

- `cargo build --locked` builds all crates. See [crates/](crates/README.md). The first build downloads libghostty-vt from `release.files.ghostty.org`. To build with no network, see [Terminal core](crates/README.md#terminal-core).
- `make check` runs the Markdown check, the [comment check](crates/README.md#code-comments), `cargo fmt --check`, `cargo clippy`, `cargo test`, and `cargo deny check`. Run it before you push.
- `make test-e2e` builds `takod`, then runs one whole session through it on the fake agent, and checks who gets terminals. See [TDD 0004](docs/tdds/0004-tests.md#end-to-end-test).
- `make fmt` formats the Markdown and the Rust code.
- `make site` opens the docs site on your Mac, and `make check-site` checks its links. See [ADR 0023](docs/adrs/0023-docs-site.md).

## Run

Run `takod` and the app from the build, with their own tako home:

```sh
export TAKO_HOME=~/.tako-dev
make run-takod &
make run-app
cargo run -p tako -- ~/repos/api
```

- `TAKO_HOME` keeps your real `~/.tako` out of it. With it set, the app doesn't start `takod`, so you start it first.
- `make run-takod` and `make run-app` build, then sign and run a private copy that an arm's sandbox can't write to. Only that copy has terminals. With `cargo run`, the rest works, and you can attach a debugger.
- Read what an arm changed before you build and run it. Its code then runs outside every sandbox. See [TDD 0016](docs/tdds/0016-terminal.md#what-a-development-build-doesnt-protect).
- The last line opens a folder in the app through the `tako` CLI.

## Before you build

Research first, write it down, then build. A change that isn't small and clear needs an ADR, RFC, or TDD first. See [Before you plan or build](AGENTS.md#before-you-plan-or-build).

## Commits

Every commit follows [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/). The [`commit` skill](.agents/skills/commit/SKILL.md) lists the types and has examples.

## Pull requests

The team tests its own PRs on a Mac and merges them. CI then checks `main` again. A PR's checks run only when it has the `run-ci` label. On a PR from outside the team, a maintainer adds it, and the PR waits for the checks. If you're an outside contributor, a maintainer also approves each run.

A change to how tako works comes with tests. [AGENTS.md](AGENTS.md#tests) says which.

To run the same checks on your Mac, see [PR checks](.github/about.md#pr-checks). Why CI works this way is in [ADR 0011](docs/adrs/0011-ci-security.md#run-ci-only-when-you-ask).

## Issues

Open an issue with one of the [issue forms](https://github.com/andresousadotpt/tako/issues/new/choose): Bug, Crash, Feature, Task, Spike, Docs, or Test.

A security problem gets a public issue too, until tako's first release. [SECURITY.md](SECURITY.md) says what to put in it, and what changes after the release.
