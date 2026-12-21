# Terminal spike

Draws a real shell in GPUI with two terminal cores, and measures both: `ghostty`, which is libghostty-vt, and `alacritty`, which is `alacritty_terminal`. The results are in [ADR 0004](../../docs/adrs/0004-code-views.md#terminal-spike-results).

It's test code for [#71](https://github.com/andresousadotpt/tako/issues/71), not part of the app. It has its own Cargo workspace, so `make check` doesn't build it.

## Run it

On a Mac, from this folder:

```sh
cargo test --release --locked
cargo run --release --locked -- parse ghostty
cargo run --release --locked -- keys alacritty 200 60
cargo run --release --locked --no-default-features -- window ghostty
```

The first build downloads the official prebuilt libghostty-vt 1.0.1 and checks its sha256. It doesn't need Zig.

A command takes a core, and the grid's columns and rows if you don't want 120 × 40:

| Command     | What it does                                                                                 |
| ----------- | -------------------------------------------------------------------------------------------- |
| `parse`     | Times the parser on 32 MB logs in memory                                                     |
| `memory`    | Fills 10 terminals with scrollback and reads the memory use                                  |
| `keys`      | Times 500 key presses in zsh and in vim, until the pixels are ready. No window               |
| `log`       | Prints 64 MB logs through the shell, and times the frames. No window                         |
| `interrupt` | Presses Ctrl-C during a fast log, and times the prompt. No window                            |
| `preview`   | Saves `vim`, `htop`, and a log as pictures in `target/`. The `htop` one shows your processes |
| `window`    | Times 100 key presses in a real window, then quits. Leave the window in front                |

## Files

| File                                   | What's in it                                                      |
| -------------------------------------- | ----------------------------------------------------------------- |
| [src/core/](src/core/mod.rs)           | The `TerminalCore` interface, and one file per core               |
| [src/screen.rs](src/screen.rs)         | The rows on screen, in a form both cores fill and GPUI draws      |
| [src/grid_view.rs](src/grid_view.rs)   | The GPUI view that draws the rows                                 |
| [src/shell.rs](src/shell.rs)           | zsh in a PTY, with a Unix socket in between, as `takod` will have |
| [src/measure/](src/measure/mod.rs)     | One file per command, and the headless app they share             |
| [src/sample_log.rs](src/sample_log.rs) | The plain, colored, and Unicode sample logs                       |
