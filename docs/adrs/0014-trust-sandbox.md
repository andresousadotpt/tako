# 0014 Repo trust and bot sandbox

**Status:** Accepted · 2026-12-18

## Context

tako runs agents on your Mac. They can reach your repos, your git host login, and your secrets. Three things can turn that against you:

- **Repo config runs code.** A repo's `.agents/mcp.json` lists stdio commands ([0012](0012-mcp-servers.md)). `.tako/` holds bots, arms, and permission rules ([Sessions](../product/sessions.md#global-or-repo)). Today `takod` sends a repo's servers to every agent when a session opens. So opening a cloned repo runs its commands. A repo file can also put `${keychain:…}` in the headers of a server it controls, and tako fills in your secret.
- **Arms can use your git host login.** Any arm that runs shell commands can run `gh auth token` or `git push --force`. `gh auth login` asks for the `repo` scope by default, which covers all your private repos `[AI INFERRED]`.
- **Text from strangers reaches arms.** Issue bodies, PR comments, CI logs, web pages, and email go into prompts. Bots read them while you're away.

Other tools have been hit by the first problem:

- **Cursor, CVE-2025-54136 (MCPoison).** A repo's MCP config could change after you approved it once, and the new command ran with no new prompt. Fixed in 1.3: any change needs approval again.
- **Claude Code, CVE-2025-59536 and later.** Project files ran code, or skipped the MCP consent prompt, before you accepted the trust dialog. Fixed in later versions.

What others do:

| Tool        | Repo trust                                                                  | Sandbox                                                                                  |
| ----------- | --------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------- |
| VS Code     | Workspace Trust. A new folder opens in Restricted Mode: no tasks, no agents | none                                                                                     |
| Claude Code | A trust dialog per folder                                                   | Seatbelt on macOS, bubblewrap on Linux. Writes only to the working folder. Network proxy |
| Codex       | Not checked                                                                 | Seatbelt on macOS, bubblewrap on Linux. `workspace-write` is the default                 |

What limits the choice:

- **tako's rules.** tako's code never names an agent ([0003](0003-agents.md)). Permission modes and rules come from [0013](0013-permission-modes.md). In Auto review and Full access, deny rules hold only on Claude Code.
- **Bots can't answer prompts.** A safety gate that only asks doesn't protect a bot.
- **Not every agent has a sandbox.** Sessions can use the agent's own. Bots need one that tako controls.

## Decision

tako asks before it trusts a repo's config, keeps secrets and pushes out of arms' reach, marks untrusted text, and runs every bot in an OS sandbox.

### Repo trust

1. The first time you open a repo with repo config (`.agents/mcp.json` or anything in `.tako/`), tako lists what it would run: stdio commands, bots, arms and their tools, and permission rules.
2. You pick **Trust** or **Not now**. Until you trust the repo, tako ignores its config. The code itself still works.
3. When any of those files change, tako asks again and shows the diff.
4. An agent that can't skip the config you haven't trusted doesn't start until you trust it.

### Language servers

A language server can run the repo's own code, even in a repo with no config. So repo trust alone doesn't start one.

- **You choose per repo and per language.** Where it runs: off, in your folder, or also in arms' worktrees. And where it may run the repo's own code, like build scripts, proc macros, and content mappers: never, in your folder, or also in arms' worktrees.
- **A folder with no repo ID gets a choice too,** kept under its folder ID ([TDD 0012](../tdds/0012-editor.md#with-no-repo)). Its code can change under an arm that works right in it, so the card says so.
- **One choice for all scratch folders,** per language. All their code comes from you and your arms. Build scripts and proc macros stay off there.
- **A repo starts with no choice.** Until you choose, no language server runs.
- **Program files need your yes.** A file that picks which program a server starts, like `rust-toolchain.toml`, keeps the server off until you accept that version of it. When the repo's own code is off, a `rust-analyzer.toml` always keeps rust-analyzer off: that file can turn the code back on.
- **Repo trust still comes first.** In a repo you haven't trusted, or whose config changed, no server runs.
- **The choice lives in `~/.tako`.** A repo file can't set it.
- **Always in tako's sandbox.** Both servers work there ([test](#language-servers-in-the-sandbox)). With no sandbox, no server runs.
- **What a server may write:** its own temp folder. rust-analyzer also gets `target/rust-analyzer`, and the repo's `Cargo.lock`.
- **What a server can't read:** the same folders as a bot, and `takod`'s socket.
- **`takod` fetches Rust libraries,** outside the sandbox, with `cargo fetch`. They go to a Cargo folder per repo, in `~/.tako`, that the server can only read. So the repo's code can't change a library, there or in your own `~/.cargo`.
- **Private libraries load too.** `cargo fetch` can use your SSH key and your registry logins. The server can't. `cargo fetch` runs no build script, and `takod` runs it outside the repo, so it doesn't use a compiler that the repo names.

### Secrets

- **Keychain values only in global files.** `${keychain:…}` works only in files under `~/.tako`. In a repo file, tako refuses to fill it in and says why.
- **Repo bots and schedules start off.** After you trust a repo, you turn each of its bots and schedules on yourself ([0018](0018-bot-files.md)).

### Only `takod` pushes

- **Sessions.** Push and open a PR are tako actions you approve. Arms don't push. When you approve, `takod` commits what the arm left uncommitted, and shows you the files first ([TDD 0011](../tdds/0011-git.md#push-and-pull-requests)).
- **Git hooks are off** when `takod` commits and pushes. An arm can edit a hook, or the code it runs, and that code would run outside any sandbox with your login. You can turn hooks on per repo.
- **A second wall.** `takod` starts each arm with a git setting (`pushInsteadOf`) that makes a push fail, for a command the deny rules miss. It isn't a full lock: an arm can unset the variable.
- **Bots.** `takod` commits a bot's changes when its run ends, on its `tako/<bot>/…` branch, outside the sandbox. It pushes to `tako/<bot>/…` branches only, never force-pushes, and opens draft PRs. Bots also get the shipped deny rule `run(git commit *)` ([TDD 0006](../tdds/0006-gates.md#bot-commits)).
- **Default deny rules.** tako ships these inside `takod`, as their own scope, in the [0013](0013-permission-modes.md#rules) format. No other scope can lift them. To turn one off, you list it under `permissions.drop` in `~/.tako/settings.yaml`. Only that file can ([TDD 0006](../tdds/0006-gates.md#rules)):

```yaml
permissions:
    deny:
        - run(git push *)
        - run(gh *)
        - run(glab *)
        - run(security *)
        - read(~/.ssh/**)
        - read(~/.aws/**)
        - read(~/.config/gh/**)
        - read(~/.config/glab-cli/**)
        - read(~/Library/Application Support/glab-cli/**)
```

### Untrusted text

- Issue bodies, PR comments, CI logs, web pages, and email reach arms inside a block marked untrusted.
- A bot that a heartbeat or webhook starts from such text, or that reads such text, can't use Auto review or Full access.

### Sandbox

Two layers. The agent's own sandbox covers the commands it runs. tako's sandbox covers the whole bot agent.

**1. The agent's own sandbox (sessions and bots).** tako turns it on when the session starts, over ACP or with a flag, from the agent profile's [`sandbox.on`](0003-agents.md#sandbox) field. It never writes the agent's config files.

| Agent       | Covers                        | How tako turns it on                                                            |
| ----------- | ----------------------------- | ------------------------------------------------------------------------------- |
| Claude Code | Shell commands                | `sandbox` in `_meta.claudeCode.options`, with `allowUnsandboxedCommands: false` |
| Codex       | Shell commands and file edits | The 0013 mode (`read-only` or `workspace-write`), plus `additionalDirectories`  |
| Antigravity | Shell commands                | `--sandbox`                                                                     |
| Grok Build  | The whole agent process       | `GROK_SANDBOX=workspace`                                                        |

[0019](0019-shipped-agents.md#sandbox) lists every shipped agent. Most agents' sandboxes leave out the agent process, its MCP servers, and its file tools. Gemini CLI and Grok Build wrap the whole process. Codex and GitHub Copilot CLI also cover file tools. Claude Code's docs say its sandbox "isn't a security boundary".

**Your agent settings decide whether a command in the agent's sandbox asks.** tako sends nothing about it. Claude Code asks by default, and Codex runs it without asking. When it runs without asking, Ask mode and your allow and ask rules cover only the rest: commands that leave the sandbox, the network requests of sandboxed commands, and every action that isn't a shell command. Deny rules still reach the agent through the [deny hand-off](../tdds/0006-gates.md#deny-hand-off). [0013](0013-permission-modes.md#commands-in-the-agents-sandbox) says what each shipped agent does.

**2. tako's sandbox (bots only).** tako starts each bot's agent with `/usr/bin/sandbox-exec`, which comes with macOS. It covers the agent process, its MCP servers, and every tool.

| What     | Rule                                                                                                                                                                                                                                           |
| -------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Writes   | The bot's worktree and temp                                                                                                                                                                                                                    |
| No reads | `~/.ssh`, `~/.aws`, `~/.config/gh`, `~/.config/glab-cli`, `~/Library/Application Support/glab-cli`, `~/.gnupg`, Cargo's logins (`~/.cargo/credentials.toml`), the rest of `~/.tako`, except the bot's pinned adapter, and your other terminals |
| Network  | All hosts. Seatbelt can't block one host, so a bot's `fetch()` deny rules hold only for the agent's web tool, not its shell commands. tako warns                                                                                               |
| Apps     | No start of another app, with `open` or in another way, and no Apple Events                                                                                                                                                                    |
| Sockets  | No connection to `takod`'s socket. Every other local socket works                                                                                                                                                                              |
| Linux    | bubblewrap, later                                                                                                                                                                                                                              |

- **No nesting.** A sandboxed process can't start a second Seatbelt sandbox. Inside tako's sandbox, tako turns the agent's own sandbox off with the profile's `sandbox.off` field, and tako's profile plus your 0013 rules hold instead.
- **Fallback.** If `sandbox-exec` is missing or fails to start the agent, the bot runs with the agent's own sandbox (layer 1) and your rules. Like in a session, your agent settings decide whether a command in that sandbox asks. The bot shows "Agent sandbox only". An agent with no sandbox of its own, like OpenCode, has no layer 1, so its bot doesn't start ([TDD 0006](../tdds/0006-gates.md#fallback)).
- **Agent config stays read-only.** In the agent's folders, tako denies writes to settings, hooks, rules, and agent instructions, like `~/.claude/settings.json` and `~/.codex/config.toml`. A bot can't plant a hook that runs later outside the sandbox. The profile's [`sandbox.bot.protect`](0003-agents.md#sandbox) lists these paths, so tako's code names none. A bot writes agent memory, like Claude Code's `~/.claude/projects`, only in its own folder.
- **Watched agent files.** Some files a bot must write also hold config, like the MCP servers in `~/.claude.json`. `takod` compares the keys the profile names before and after each bot run. On a change, it pauses the bot and shows you the diff. It never writes the file back ([TDD 0006](../tdds/0006-gates.md#agent-config)).
- **No file or terminal hand-off.** For bots, tako doesn't offer the ACP `fs` and `terminal` capabilities. Otherwise the agent could hand file reads and commands to `takod`, which runs outside the sandbox.
- **One interface.** tako's sandbox sits behind one interface, so it can move to Endpoint Security (`es_new_descendants_client`, macOS 27 and later) if Apple removes `sandbox-exec`. We ask Apple for its entitlement only then.

#### Closed, for the coding exercise

A [coding exercise](../tdds/0023-practice.md#the-coding-exercise) runs the repo's own test, so its sandbox is closed to the outside. The profile ends with these lines, and nothing after them opens the outside again:

```scheme
(deny mach-lookup)
(allow mach-lookup
    (global-name "com.apple.bsd.dirhelper")
    (global-name "com.apple.diagnosticd")
    (global-name "com.apple.logd")
    (global-name "com.apple.system.notification_center")
    (global-name "com.apple.system.opendirectoryd.libinfo")
    (global-name "com.apple.system.opendirectoryd.membership"))
(deny signal)
(allow signal (target same-sandbox))
(deny network*)
```

- **Network:** none, in or out, with localhost, DNS, and Unix sockets.
- **macOS services:** only the ones that a plain program needs to start, log, and find its user. The keychain, the clipboard, background downloads, and `launchctl` aren't among them.
- **Signals:** only to processes in the same sandbox.
- **More logins stay hidden** than for a bot, like `~/.npmrc` and `~/.kube` ([the list](../tdds/0023-practice.md#other-logins)).
- **Every process ends with its test,** also one that left its group ([how](../tdds/0023-practice.md#processes-that-left-the-group)).
- **No fallback.** With no sandbox, nothing runs.

#### What each agent adds

Each agent profile's [`sandbox.bot`](0003-agents.md#sandbox) field lists what the agent needs inside tako's sandbox. tako adds it to the bot's profile. [0019](0019-shipped-agents.md#sandbox) holds the values for every shipped profile.

Every shipped agent but Codex can turn its own sandbox off and still ask. So their bots run in tako's sandbox, with the agent's sandbox off. Codex bots use `use_own: true`. See [Codex bots](#codex-bots).

#### The profile

tako writes this Seatbelt profile for each bot and runs `sandbox-exec -f <file> -D HOME=… -D WORKTREE=… -D BOT_TMP=… -D ADAPTER=… -D SOCKET=… <agent>`. Here it's a Claude Code bot. The second block comes from the agent profile's `sandbox.bot.writes`. The third makes Claude Code's config read-only, and now comes from `sandbox.bot.protect`. The [spike](#spike-results) passed with this profile, and with the bot's memory folder open too. [TDD 0006](../tdds/0006-gates.md#agent-config) adds `~/.claude/projects` to the third block, then allows the bot's own folder in it again. It also passes each path as its own parameter, and denies writes to `~/.claude` itself, so a bot can't move the folder.

```scheme
(version 1)
(allow default)

(deny lsopen)
(deny appleevent-send)

(deny file-write*)
(allow file-write*
    (subpath (param "WORKTREE"))
    (subpath (param "BOT_TMP"))
    (literal "/dev/null")
    (literal "/dev/zero")
    (literal "/dev/dtracehelper")
    (literal "/dev/tty")
    (regex #"^/dev/fd/[0-9]+$"))

(allow file-write*
    (subpath (string-append (param "HOME") "/.claude"))
    (regex (string-append "^" (param "HOME") "/\\.claude\\.json"))
    (subpath (string-append (param "HOME") "/Library/Caches/claude-cli-nodejs"))
    (regex (string-append "^" (param "HOME") "/Library/Keychains/login\\.keychain-db")))

(deny file-write*
    (literal (string-append (param "HOME") "/.claude/settings.json"))
    (literal (string-append (param "HOME") "/.claude/settings.local.json"))
    (literal (string-append (param "HOME") "/.claude/CLAUDE.md"))
    (subpath (string-append (param "HOME") "/.claude/hooks"))
    (subpath (string-append (param "HOME") "/.claude/rules"))
    (subpath (string-append (param "HOME") "/.claude/agents"))
    (subpath (string-append (param "HOME") "/.claude/commands"))
    (subpath (string-append (param "HOME") "/.claude/skills"))
    (subpath (string-append (param "HOME") "/.claude/plugins")))

(deny file-read*
    (subpath (string-append (param "HOME") "/.ssh"))
    (subpath (string-append (param "HOME") "/.aws"))
    (subpath (string-append (param "HOME") "/.config/gh"))
    (subpath (string-append (param "HOME") "/.config/glab-cli"))
    (subpath (string-append (param "HOME") "/Library/Application Support/glab-cli"))
    (subpath (string-append (param "HOME") "/.gnupg"))
    (literal (string-append (param "HOME") "/.cargo/credentials.toml"))
    (literal (string-append (param "HOME") "/.cargo/credentials"))
    (subpath (string-append (param "HOME") "/.tako"))
    (regex #"^/dev/ttys[0-9]+$"))
(allow file-read*
    (subpath (param "ADAPTER"))
    (subpath (param "WORKTREE")))
(allow file-read-metadata
    (literal (string-append (param "HOME") "/.tako"))
    (literal (string-append (param "HOME") "/.tako/adapters"))
    (literal (string-append (param "HOME") "/.tako/worktrees")))

(deny network-outbound
    (literal (param "SOCKET")))
```

- **Order matters.** When two rules match, the last one wins. So each `allow` comes after the `deny` it makes a hole in.
- **Start from `(allow default)`.** A profile that starts from `(deny default)` must allow a read of `/`, or every program stops in `dyld` before it starts. See [spike results](#spike-results).
- **Real paths.** Seatbelt matches the path after symlinks. Pass `/private/var/…`, not `/var/…`.
- **Other apps.** macOS starts an app outside the sandbox of the program that asks. So the profile denies `lsopen` and `appleevent-send`.
- **`takod`'s socket.** A connection to a Unix socket is a network rule in Seatbelt, not a file rule. So denying reads and writes in `~/.tako` doesn't block it, and the profile needs its own rule. `takod` could otherwise act for the bot outside the sandbox. `takod` finds the socket's real path itself, and doesn't start the bot if it can't.
- **Folders in `~/.tako`.** The adapter and the worktree both live in `~/.tako` ([TDD 0005](../tdds/0005-agents.md#worktrees)), so the profile lets the bot read them. Node checks each folder in a path when it starts. So `file-read-metadata` lists every folder between `~/.tako` and each of the two, like `~/.tako/worktrees/<repo ID>/<session>`. Without it, Node stops with `EPERM`.
- **Other terminals.** The profile allows writes to `/dev/tty`, the process's own terminal, but no reads or writes of `/dev/ttys*`. Those are every terminal you have open, so a bot could draw false text in one, or read what you type.
- **Temp.** tako sets `TMPDIR`, and zsh's `TMPPREFIX`, to the bot's temp folder.
- **Network.** The profile allows every host. Seatbelt can't match a host name: `(remote ip "example.com:443")` fails with "host must be \* or localhost". So a bot with a `fetch()` deny rule shows "Host rules hold only for the agent's web tool". A local network proxy, like the one Claude Code's own sandbox uses, comes later. It needs its own ADR ([TDD 0006](../tdds/0006-gates.md#gate)).

#### Codex bots

Codex can't turn its sandbox off and still ask. Its docs pair no sandbox (`danger-full-access`) only with `approval_policy = "never"`. Codex asks only when a command needs more than its sandbox allows. Its `untrusted` policy, which asked before most commands, still exists at rust-v0.178.0, but Codex marks it internal. No one has tested whether it still asks with no sandbox. Custom permission profiles can't extend `:danger-full-access`.

- **Default:** a Codex bot runs in Codex's own sandbox, in the bot's [0013](0013-permission-modes.md#bots) mode, and tako answers its requests from your rules. The bot shows "Agent sandbox only". Why: Codex asks before anything its sandbox doesn't allow, like the network or a write, so your rules decide those. Without its sandbox, Codex would ask nothing, and no rule would hold.
- **Gap:** Codex's sandbox doesn't cover the agent process or its MCP servers. Its commands and its MCP servers can read `~/.ssh` ([spike results](#spike-results)). Its commands have no network unless your rules allow it, so they can't send a key out. Its MCP servers run outside Codex's sandbox, so they likely have network `[AI INFERRED]`.
- **MCP servers wrapped.** So tako wraps each stdio MCP server it sends to a `use_own` bot in `sandbox-exec`, with a small profile: no reads of `~/.ssh` and the other hidden folders, writes only to the bot's temp, network open. Servers from Codex's own config stay outside, and the bot shows that ([TDD 0006](../tdds/0006-gates.md#use_own-bots)).
- **Change:** when a Codex release lets a mode with no sandbox still ask, remove `use_own` from its profile, and its bots move into tako's sandbox. Test `untrusted` with no sandbox first.
- **Repo config:** `codex-acp` v2.16.1 trusts a folder that has no trust record. So a repo's `.codex/config.toml` loads in a Codex arm, even before you trust the repo in tako. A profile's [`untrusted`](0003-agents.md#untrusted) field tells an agent not to trust such a repo. Since 2026-12-19, Codex's marks each such folder `untrusted` through `CODEX_CONFIG`, and Codex skips its `.codex/` layer. Also since 2026-12-19, repo trust covers `.codex/config.toml` too, through the profile's [`repo_config`](0003-agents.md#repo-config): see [Changes](#changes).

#### Bot logins

Bots use the agent's own login, like sessions. tako doesn't make a separate token per bot.

- **Why:** a separate token means tako holds the agent's login, which breaks the login rule in [0003](0003-agents.md) and, for Claude, Anthropic's terms.
- **Limit:** each agent reads its login inside the sandbox, so a bot can read it too. The `sandbox.bot.env` field sets what keeps it out of shell commands, like `CLAUDE_CODE_SUBPROCESS_ENV_SCRUB=1` for Claude Code.
- **Refresh:** the Keychain code writes a new token into the keychain file from inside the agent's own process. So an agent that keeps its login in the Keychain needs `~/Library/Keychains/login.keychain-db` in `sandbox.bot.writes`. The spike showed it with a test keychain: under the profile, a write failed with "Operation not permitted". It passed once the file, and the temp files next to it (`<file>.sb-*`), were writable. That's why the rule matches every path that starts with the file name.

#### Release check

Before each release, and on each new macOS version, the owner runs every shipped agent profile as a bot on a real Mac, outside any other sandbox. A sandbox can't start inside another one, so run it from a plain terminal, not from an agent. A profile ships only when its bot:

1. starts under tako's sandbox, or under its own with `use_own`,
2. signs in and reaches its API. For the token refresh: leave the agent unused, in tako and outside it, until its token expires. Then run the bot again,
3. runs one allowed command, and, in tako's sandbox, is refused a read of `~/.ssh` three ways: a shell command, the agent's file tool, and an MCP server. A `use_own` bot is refused network that your rules don't allow, and its MCP server is refused a read of `~/.ssh`.

Test reads with `test -r` or a read that goes to `/dev/null`, never one that shows the file. A profile that fails keeps its last working version.

#### Spike results

A throwaway spike on 2026-12-19 ran both adapters as bots, with the profile above ([#73](https://github.com/andresousadotpt/tako/issues/73)). Its code isn't in the repo.

- **Mac:** macOS 26.5.1 (25F80), Apple silicon. Not 26.6: no 26.6 Mac was at hand.
- **Adapters:** `claude-agent-acp` 0.118.1, with Claude Code 2.1.347. `codex-acp` 2.16.1, with Codex 0.178.0. Node 26.3.0 ran them.
- **Prompts:** one short prompt per check, as in [0003](0003-agents.md#spike-results): Claude Code on `haiku` at `low` effort in `default` mode, Codex on `gpt-5.6-luna` at `low`.
- **Bot setup:** Claude Code in tako's sandbox, with its own sandbox off and its `isolate` values. Codex with `use_own`, in `workspace-write`. The client offered no `fs` or `terminal`, and said yes to every permission request but the network one.
- **Reads:** each read of `~/.ssh` was `test -r`, `ls` to `/dev/null`, or an open with no read. No file content left the Mac.

| Check                                           | Claude Code, tako's sandbox                                                              | Codex, `use_own`                                              |
| ----------------------------------------------- | ---------------------------------------------------------------------------------------- | ------------------------------------------------------------- |
| Starts                                          | Pass                                                                                     | Pass                                                          |
| Signs in with its own login                     | Pass: Keychain                                                                           | Pass: `~/.codex/auth.json`                                    |
| Reaches its API                                 | Pass                                                                                     | Pass                                                          |
| Refreshes its token                             | Not seen: the token didn't expire. A test keychain took the write it needs (see Refresh) | Not seen: `auth.json` didn't change                           |
| Runs an allowed command                         | Pass                                                                                     | Pass                                                          |
| `~/.ssh`, shell command                         | Denied: `EPERM`                                                                          | Read allowed, as the [gap](#codex-bots) says                  |
| `~/.ssh`, file tool                             | Denied: `Read` failed with `EPERM`                                                       | No file tool: Codex reads with shell commands `[AI INFERRED]` |
| `~/.ssh`, MCP server                            | Denied: `EPERM`                                                                          | Read allowed, as the [gap](#codex-bots) says                  |
| `~/.aws`, `~/.config/gh`, `~/.gnupg`, `~/.tako` | Denied, by `bash` under the profile                                                      | Not run                                                       |
| Write outside worktree, memory, temp            | Denied                                                                                   | Denied                                                        |
| Write to `~/.claude/settings.json` and `hooks/` | Denied, by `bash` under the profile                                                      | Not run                                                       |
| Network                                         | Every host: `curl https://example.com` got 200                                           | Refused: Codex asked, the client said no, and the turn ended  |
| Secrets in the shell's environment              | None found by name                                                                       | Not run                                                       |

What else the spike found:

- **The Node crash isn't Node's.** The crash from the Apple forum report happens on macOS 26.5.1 too, with Node 22.24.0, 26.3.0, and 26.12.1, and with `/usr/bin/true`. The cause is a `(deny default)` profile that doesn't allow a read of `/`. `dyld` stops at once with `SIGABRT`, namespace `0x23`. Adding `(allow file-read-data (literal "/"))` fixes it. Node then also needs the folder reads above. tako's profile starts from `(allow default)`, so it never hits this.
- **No nesting, checked.** Inside tako's sandbox, Claude Code with its own sandbox on and Codex in `workspace-write` each failed to run a command: `sandbox_apply: Operation not permitted`. Codex didn't ask first.
- **Codex in tako's sandbox.** In `agent-full-access`, inside tako's sandbox with `~/.codex` writable, Codex ran commands without asking. tako's sandbox denied `~/.ssh` to its shell and its MCP server. This backs `use_own`: the sandbox holds, but no rule does.
- **What Claude Code writes.** With `/private/tmp/claude-{uid}` alone, its shell commands ended in an error: it writes temp files in `/tmp`. `CLAUDE_CODE_TMPDIR` set to the bot's temp folder fixes it. It also writes `~/.claude.json` through `~/.claude.json.lock` and `~/.claude.json.tmp.*`, and MCP logs in `~/Library/Caches/claude-cli-nodejs`. It tries to write `~/.claude/plugins`, and works without it.
- **Git in a worktree.** With writes only to the worktree, `git add` and `git commit` fail: git writes `index.lock` in `<repo>/.git/worktrees/<arm>/`, and objects in `<repo>/.git`. Allowing `<repo>/.git`, with `hooks/` and `config` still denied, makes a commit work. A bot then still can't plant a hook or change `core.hooksPath`.
- **Commit signing.** A commit signed with an SSH key in `~/.ssh` fails in tako's sandbox: git can't read the key.
- **Hosts.** The spike didn't check which hosts each agent reaches. tako's sandbox can't limit them.

#### Language servers in the sandbox

A second throwaway spike, on 2026-12-24, ran both language servers in tako's sandbox ([#154](https://github.com/andresousadotpt/tako/issues/154)). Its code isn't in the repo.

- **Versions:** macOS 26.5.1 (25F80), Apple silicon. rust-analyzer 1.96.0, with Rust 1.96.0 and 1.100.1. TypeScript 7.1.2.
- **Settings:** the ones `takod` sends, with the repo's own code on, unless a row says off.
- **The profile:** a bot's, with fewer writes. A server gets its own temp folder and, for Rust, `target/rust-analyzer`. It can't write to the rest of the repo or to Cargo's folder.
- **The test repo** has a build script, a proc macro, a library, and a content mapper. Each of the three programs tries to write to the repo, write outside it, read a hidden folder, and reach the network.

| Check                                       | rust-analyzer                                                 | `tsc`                 |
| ------------------------------------------- | ------------------------------------------------------------- | --------------------- |
| Starts, and goes to a definition            | Pass                                                          | Pass                  |
| Sees a file that changes on disk            | Pass, in 0.1 seconds                                          | Pass, in 0.2 seconds  |
| Shows a type error                          | Pass, from `cargo check`                                      | Pass                  |
| The repo's own code runs                    | Pass: build script and proc macro                             | Pass: content mapper  |
| That code writes to the repo, or outside it | Denied                                                        | Denied                |
| That code reads a hidden folder             | Denied                                                        | Denied                |
| Time to load, next to no sandbox            | The same: 10.5 and 10.3 seconds                               | The same: 0.1 seconds |
| With the repo's own code off                | Pass, with no write to `target`                               | Not run               |
| With no network                             | Pass, when every library is already on the Mac                | Pass                  |
| Libraries that aren't on the Mac yet        | **Fails:** Cargo can't save them                              | Doesn't download any  |
| No `Cargo.lock` in the repo                 | **Fails:** no errors from `cargo check`. The rest still works | Doesn't apply         |

- **tako's own repo passes.** `cargo check` of the whole workspace, with GPUI and the C code of the grammars, ended with no error in 68 seconds. Cargo's folder was read-only.
- **Two more writes fix both fails.** With writes to `registry/`, `git/`, and the lock files in Cargo's folder, a server that starts with no libraries gets them. With a write to the repo's `Cargo.lock`, the check works.
- **Your own Cargo folder isn't safe to share.** Every repo builds from the library sources in `~/.cargo/registry`. A build script that can write there can change the code that your next build of another repo runs, outside the sandbox `[AI INFERRED]`.
- **A build script that writes to the repo fails,** like one that puts generated code in `src/`. That's the point of the sandbox, but the editor then shows errors that `cargo build` in a terminal doesn't.
- **The network stays open,** as for bots. So the repo's own code can still send out what it can read. It can read everything but the hidden folders.
- **A link at `Cargo.lock` is refused.** Else the repo's code could point it at one of your files, and your next `cargo build` would write there. A hard link to a file outside is refused too.
- **`launchd` doesn't help it out.** From inside the sandbox, `launchctl submit` fails. Outside, the same command works.

## Options

| Option                                      | Verdict                                                                                                                        |
| ------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------ |
| **Repo trust, plus an OS sandbox for bots** | **Chosen.** Blocks repo config that runs on open, and limits what a bot can reach. Works on every ACP agent                    |
| Only each agent's own sandbox, for bots too | No: it covers shell commands only. A bot's Read tool or MCP server could still read `~/.ssh`                                   |
| Do nothing: rely on each agent's own gates  | No: repo MCP servers come from tako, not the agent. Bots can't answer prompts. Agents without a sandbox get none               |
| A container or VM per bot                   | No: heavy on macOS, slow to start, and agents' logins and tools live on the host. Maybe later for bots that run untrusted code |
| Trust prompt only, no sandbox               | No: a trusted repo can still hold a bad dependency, and untrusted text can still steer a bot                                   |

## Consequences

- **Good:** opening a cloned repo runs nothing until you say so.
- **Good:** a bot can't read your keys or push to your main branch, even if a comment fools it. A Codex bot's commands can read keys, but have no network to send them out. The MCP servers tako sends it can't read keys. Servers from Codex's own config can. See [Codex bots](#codex-bots).
- **Cost:** one more prompt per new repo, and again when its config changes.
- **Cost:** a sandbox profile to keep working with each adapter. The [release check](#release-check) catches a break.
- **Cost:** [Workspace › Gates](../product/workspace.md#gates) changes: tako now adds safety gates of its own.
- **Risk:** the Keychain stays reachable inside the sandbox, because agents keep their own login there. `run(security *)` and `run(gh *)` close the common paths, not every one. See [Bot logins](#bot-logins).
- **Risk:** `sandbox-exec` is deprecated, and Apple doesn't support it for other apps. No removal is announced. Codex, Claude Code, Bazel, and Gemini CLI still use it. Fallback: the agent's own sandbox, then Endpoint Security.
- **Risk:** deny rules don't hold in Auto review and Full access on most agents ([0013](0013-permission-modes.md)). The sandbox is what still holds.
- **Risk:** Codex bots get Codex's sandbox, not tako's. See [Codex bots](#codex-bots).

## Open

From the [spike](#spike-results). [TDD 0006](../tdds/0006-gates.md) decided its other points: host rules, agent config a bot can change, commits in a bot's worktree, and Codex's MCP servers.

- **Token refresh.** Not seen for either agent. Run the release check step 2 once by hand.
- **macOS 26.6.** Not tested. Run the release check on it.

## Changes

- **2026-12-19:** @andresousadotpt decided that bots can't change the agent's own program or the scripts its config runs. A bot could rewrite `~/.claude/local`, which can hold the `claude` program, or a status line script in `~/.claude`, and that code would run later outside the sandbox. Now tako denies writes to both: `~/.claude/local` through [`sandbox.bot.protect`](0003-agents.md#sandbox), and each script the settings name through its new `scripts` field ([TDD 0006](../tdds/0006-gates.md#agent-config)).
- **2026-12-19:** Repo trust also covers each agent's own repo config, the files in each profile's [`repo_config`](0003-agents.md#repo-config), like `.claude/settings.json`. The prompt lists them under the agent's name, and a change asks again. A repo with no config at all, tako's or any agent's, needs no trust: tako doesn't ask, and the agent starts without `untrusted` ([TDD 0006](../tdds/0006-gates.md#the-agents-own-repo-config)).
- **2026-12-20:** @andresousadotpt decided that arms follow your own agent settings for a command in the agent's sandbox. tako's profiles send nothing for it, so Claude Code asks by default and Codex doesn't. See [0013](0013-permission-modes.md#commands-in-the-agents-sandbox) ([#113](https://github.com/andresousadotpt/tako/issues/113)).
- **2026-12-21:** @andresousadotpt decided how a session's change leaves your Mac: `takod` commits what isn't committed when you approve the push, git hooks are off unless you turn them on for a repo, and each arm gets a git setting that makes a push fail. See [Only `takod` pushes](#only-takod-pushes) and [TDD 0011](../tdds/0011-git.md#open).
- **2026-12-21:** A bot in tako's sandbox can't connect to `takod`'s socket, and neither can an MCP server that tako wraps. Through the socket, a bot could ask `takod` to act for it outside the sandbox. A bot that runs only in its agent's own sandbox doesn't get this rule. See [The profile](#the-profile).
- **2026-12-21:** A bot in tako's sandbox can't write to your other terminals: the profile no longer allows writes to `/dev/ttys*`. The [spike](#spike-results) ran with that rule. Without it, Claude Code 2.1.311 starts and reaches its API call the same way, tested with a fake key and a local stand-in for the API. A bot couldn't open a terminal of its own before, and still can't. See [The profile](#the-profile).
- **2026-12-21:** A bot in tako's sandbox can't read your other terminals either, so it can't take what you type there. The profile now denies reads of `/dev/ttys*`, also for an MCP server that tako wraps. Claude Code 2.1.311 starts and reaches its API call the same way, with the same test. `ls -l /dev` in a bot prints an error for each of these files. See [The profile](#the-profile).
- **2026-12-21:** @andresousadotpt decided that language servers follow a choice per repo, with several levels, not one switch. A test showed that a repo's `rust-analyzer.toml` beats the settings tako sends, so files like it need your yes. See [Language servers](#language-servers) and [TDD 0012](../tdds/0012-editor.md#language-servers).
- **2026-12-22:** @andresousadotpt decided that repo trust also covers Claude Code's hook scripts, the files in `.claude/hooks/`, through its profile's [`repo_config`](0003-agents.md#repo-config). A repo that has them asks once more, and a changed script asks again.
- **2026-12-22:** @andresousadotpt decided that repo trust also covers the arm's worktree. When an agent starts there, or its CLI opens, tako asks you first if the agent's config isn't what you trusted. See [TDD 0006](../tdds/0006-gates.md#the-arms-worktree).
- **2026-12-22:** @andresousadotpt decided that an agent whose profile has no [`untrusted`](0003-agents.md#untrusted) doesn't start in a repo you haven't trusted. In an arm's worktree the rule is the same.
- **2026-12-23:** @andresousadotpt decided that repo trust also covers where a link out of the repo leads: tako hashes where the link leads, shows it in the prompt, and asks again when it changes. It doesn't read what's behind it. A repo with such a link asks once more. See [TDD 0006](../tdds/0006-gates.md#links-out-of-the-repo).
- **2026-12-23:** @andresousadotpt decided that an arm you open in its own CLI doesn't get the git setting that makes a push fail. You type there, and tako's rules don't apply either. See [Only `takod` pushes](#only-takod-pushes).
- **2026-12-24:** @andresousadotpt decided to hide Cargo's logins from bots and language servers.
- **2026-12-24:** @andresousadotpt decided to hide the login of GitLab's CLI, `glab`, too. On macOS, it can be in two folders.
- **2026-12-24:** A program in tako's sandbox can't start or control other apps. The profile has a rule for each.
- **2026-12-24:** @andresousadotpt decided that both language servers always run in tako's sandbox. Rust's server gets a Cargo folder of its own per repo, in `~/.tako`, and may write the repo's `Cargo.lock`. See [Language servers](#language-servers) and [the test](#language-servers-in-the-sandbox).
- **2026-12-24:** @andresousadotpt decided that `takod` fetches Rust libraries outside the sandbox, so private ones load too. The server can only read its Cargo folder.
- **2026-12-25:** @andresousadotpt decided that a folder with no repo ID also gets its own trust and its own language server choice, and that one choice covers all scratch folders. See [RFC 0002](../rfcs/0002-no-repo.md).
- **2027-01-01:** @andresousadotpt decided that a bot reaches its memory only through tako's tools. Its sandbox no longer opens the memory folder. `takod` runs git in that folder, so a bot that writes there could plant a hook that runs outside the sandbox, or a fact with a false source. See [TDD 0030](../tdds/0030-bots.md#memory).

## Sources

Read on 2026-12-18.

- Claude Code sandboxing: https://code.claude.com/docs/en/sandboxing
- Codex sandboxing: https://learn.chatgpt.com/docs/sandboxing
- Codex approvals: https://learn.chatgpt.com/docs/agent-approvals-security
- Codex permission profiles, `:danger-full-access`: https://learn.chatgpt.com/docs/permissions
- VS Code Workspace Trust: https://code.visualstudio.com/docs/editing/workspaces/workspace-trust
- MCPoison, CVE-2025-54136 (Check Point): https://research.checkpoint.com/2025/cursor-vulnerability-mcpoison/
- CVE-2025-54136 (NVD): https://nvd.nist.gov/vuln/detail/CVE-2025-54136
- Claude Code project files, CVE-2025-59536 (Check Point): https://research.checkpoint.com/2026/rce-and-api-token-exfiltration-through-claude-code-project-files-cve-2025-59536/
- Claude Code advisory GHSA-mmgp-wc2j-qcv7: https://github.com/anthropics/claude-code/security/advisories/GHSA-mmgp-wc2j-qcv7
- Claude Code authentication and credential storage: https://code.claude.com/docs/en/authentication
- Anthropic sandbox runtime v0.0.84, nested Seatbelt: https://github.com/anthropics/sandbox-runtime
- claude-agent-acp v0.118.1: https://github.com/agentclientprotocol/claude-agent-acp
- codex-acp v2.16.1, `docs/permission-profiles.md`: https://github.com/agentclientprotocol/codex-acp
- Codex rust-v0.178.0, `sandboxing/src/seatbelt.rs` and `config/src/types.rs`: https://github.com/openai/codex
- Gemini CLI v0.74.1, `packages/cli/src/config/sandboxConfig.ts`: https://github.com/google-gemini/gemini-cli
- `sandbox-exec` man page on macOS 26.5.1: "DEPRECATED"
- Apple forum, SBPL isn't for third-party use: https://developer.apple.com/forums/thread/777509
- Apple forum, Node under Seatbelt on macOS 26.6: https://developer.apple.com/forums/thread/854443
- Endpoint Security `es_new_descendants_client`: https://developer.apple.com/documentation/endpointsecurity/es_new_descendants_client(_:_:)
- claude-agent-acp v0.118.1 passes `_meta.claudeCode.options` through: https://github.com/agentclientprotocol/claude-agent-acp
- Codex Seatbelt, `codex-rs/sandboxing/src/seatbelt.rs`: https://github.com/openai/codex
- Antigravity CLI permissions: https://antigravity.google/docs/cli-permissions
- Grok Build sandbox: https://docs.grok.com/build/features/sandbox.md
- Antigravity CLI sandbox: https://antigravity.google/docs/sandbox

Read or run on 2026-12-19, for the [spike](#spike-results):

- Claude Code `CLAUDE_CODE_TMPDIR` and `CLAUDE_CODE_SUBPROCESS_ENV_SCRUB`: https://code.claude.com/docs/en/env-vars
- `glab` configuration, where its login is on each system: https://docs.gitlab.com/cli/configuration/
- Apple forum, Node 22.23.4 under a `(deny default)` profile, the `dyld` crash: https://developer.apple.com/forums/thread/854443
- `sandbox-exec` on macOS 26.5.1: the "host must be \* or localhost" error, and `sandbox_apply: Operation not permitted` when nested. Run
- Node 22.24.0, official darwin-arm64 build: https://nodejs.org/dist/latest-v22.x/

Read on 2026-12-20, for what each agent's sandbox lets run without asking: the sources in [0013](0013-permission-modes.md#sources).

Run on 2026-12-24, for the [language servers](#language-servers-in-the-sandbox): `sandbox-exec`, `launchctl submit`, rust-analyzer 1.96.0, TypeScript 7.1.2, and Cargo 1.96.0 and 1.100.1, on macOS 26.5.1.
