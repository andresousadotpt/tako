# 0025 Getting an agent: use yours, or install one from a list

**Status:** Accepted · 2026-12-30

## Context

You should be able to open tako and send a message. If you have Claude Code or Codex, nothing else should be needed. Today no arm can start on a new Mac ([#296](https://github.com/andresousadotpt/tako/issues/296)):

- **Nothing fetches the adapter.** `takod` can, but the app never asks it to.
- **The fetch brings a second copy of the agent.** About 380 MB for Claude Code and 395 MB for Codex, also when you have both.
- **It needs Node and npm.** Without them, the agent can't start.
- **Six of the eight agents have no profile yet** ([0019](0019-shipped-agents.md), [#297](https://github.com/andresousadotpt/tako/issues/297)).

What we found on 2026-12-30:

- **Both adapters can run your own agent.** `claude-agent-acp` 0.118.1 reads `CLAUDE_CODE_EXECUTABLE`, and `codex-acp` 2.16.1 reads `CODEX_PATH`.
- **The adapter alone is small.** Without the agent's program, the packages in our lockfiles add up to 56 MB for Claude Code and 15 MB for Codex.
- **The other six agents need no adapter.** They speak ACP themselves.
- **The [ACP registry](https://agentclientprotocol.com/get-started/registry) is a public list of 46 agents.** Each has a version and a way to install it. Our eight are all in it. Zed installs agents from it, and so does OpenBot. OpenBot also uses the agent you installed.
- **tako could install 37 of the 46 on this Mac.** 22 are npm packages and 15 are programs with a checksum. Seven programs have no checksum, like Cursor's, and two agents need Python's `uvx`.
- **Anthropic lets a product run Claude Code** when its program isn't changed, no sign-in method is removed, and you sign in with your own account. The adapter's Agent SDK isn't open source.

## Decision

On 2026-12-30, @andresousadotpt decided that tako uses the agents you have, with their own logins, and shows a list of agents that it can install, with the ACP registry as its source. They accepted the details below on the same day.

**1. Your own agent comes first.** tako looks for each agent on your `PATH`, and runs that program with your login.

- A profile gets [`own_program`](0003-agents.md#start): the command to look for, the env variable that hands it to the adapter, and the oldest version that works. With an older agent, tako says so and offers its own copy.
- With a version tako didn't test, it still runs, and Settings shows both versions.

**2. The adapter comes by itself.** When you send the first message to Claude Code or Codex, tako fetches only the adapter, checks it as today ([0003](0003-agents.md#agent-profiles)), and starts the arm. The arm shows the progress. You never answer a question about it.

**3. No Node needed.** tako uses your Node when it's version 22 or newer. If not, it fetches one pinned Node, about 31 MB, into `~/.tako/`, and checks its checksum.

**4. A list of agents to install.** **Add agent** in Settings › Agents and models opens it. It also shows when tako finds no agent.

| Group            | What's in it                                                   | What tako knows about it                     |
| ---------------- | -------------------------------------------------------------- | -------------------------------------------- |
| Tested with tako | The agents with a [shipped profile](0019-shipped-agents.md)    | Its modes, deny rules, sandbox, and config   |
| More agents      | The rest of the ACP registry, and **Your own**, a profile file | How to start it. The row says what's missing |

**5. How tako installs one.**

- Only when you click **Install**. The row shows the size, where it comes from, and its license.
- Into `~/.tako/`, never into your system. **Remove** deletes it. Your own agent always wins over tako's copy.
- With a checksum: the profile's for a tested agent, npm's or the registry's for the rest. With no checksum, or when it needs `uvx`, tako doesn't install it, and shows the agent's own page.
- A tested agent gets a new version with a tako release. Another one shows **Update**, and never updates by itself.

**6. The registry is only data.** `takod` reads it when you open the list, and keeps the last copy for when you're offline. It never changes how a tested agent starts: tako's own profile does that.

**7. You sign in with the agent's own command,** in a tako terminal. tako never sees your token ([0003](0003-agents.md)).

## Options

| Option                                    | Verdict                                                                                                           |
| ----------------------------------------- | ----------------------------------------------------------------------------------------------------------------- |
| **Use yours, fetch the rest, and a list** | **Chosen.** Nothing to set up when you have an agent, and one click when you don't                                |
| Put the adapters inside tako              | No: it saves one 15 to 56 MB download, but it ships Anthropic's SDK, which isn't open source, in every tako       |
| Put whole agents inside tako              | No: Conductor does it. It adds about 700 MB for two agents, and each is out of date between tako releases         |
| Run the agents' terminal UIs, like Orca   | No: tako's approvals, diffs, and learning gates need ACP ([0003](0003-agents.md)). A terminal is still a fallback |
| Only the registry, for every agent        | No: it has no deny rules, sandbox, or trust config, and a version can change every hour                           |
| Keep today's full fetch                   | No: 380 MB and Node, for an agent you already have                                                                |

## Consequences

- **Good:** with Claude Code or Codex installed, the first message works. With no agent, you're one click and one sign-in away.
- **Cost:** tako runs agent versions it didn't test. ADR 0003 pinned the adapter and the agent together. Now only the adapter is pinned.
- **Risk:** a new Claude Code or Codex can break its adapter. Then the arm's error offers tako's own tested copy.
- **Risk:** an agent from **More agents** gets no deny rules or repo trust from tako. tako still asks for what the agent asks for over ACP. A bot on one shows a warning, as with your own profiles today.
- **Risk:** Anthropic's terms on Claude logins in other products stay as [0003](0003-agents.md#consequences) says.

This changes [0003](0003-agents.md): the agent itself is no longer pinned. When this ADR is accepted, 0003, [TDD 0005](../tdds/0005-agents.md), [Settings](../product/settings.md#agents-and-models), and the glossary change with the build.

## Plan

1. Fix #296: your own agent, the small adapter, and the fetch with the first message.
2. The six missing profiles, OpenCode first (#297).
3. The list with **Install**, **Update**, and **Remove**. Node when you have none. [TDD 0005](../tdds/0005-agents.md#agents-you-install) says how it works.

@andresousadotpt approved the mockups on 2026-12-30:

- [Screen 257](../../design/previews/repos-and-settings/257-add-agent.png): the list.
- [Screen 258](../../design/previews/repos-and-settings/258-getting-an-agent.png): the first message, no agent, the install and sign-in, and what goes wrong. Its buttons **Use yours** and **Use tako's copy** aren't built: @andresousadotpt decided on 2026-12-30 that your own agent always wins, with no choice to make.
- A failed install in the list on the New session page, removing an agent that no arm uses, and no **Sign in** in Settings with no session. @andresousadotpt approved these too on 2026-12-30.
- **Show details**, opened, when a fetch fails: the program's error text shows under the reason, in the same box, and the button says **Hide details**. A long text wraps, and the box grows. @andresousadotpt approved this on 2026-12-30.

## Open

- **Claude Desktop without the `claude` command.** Does it hold a Claude Code that tako can run? Until we know, tako offers its own copy.
- **A sign-in check.** Which agents can say that you're signed in, without tako reading a token? Until we know, tako only says **Signed out**, after the agent itself said so.
- **Kiro CLI and Grok Build.** They stay in **More agents** until their profiles ship ([0019](0019-shipped-agents.md#not-shipped-yet)).

## Sources

Read on 2026-12-30.

- `claude-agent-acp` 0.118.1 and `codex-acp` 2.16.1, the npm packages: https://registry.npmjs.org/@agentclientprotocol/claude-agent-acp/0.118.1 and https://registry.npmjs.org/@agentclientprotocol/codex-acp/2.16.1
- Package sizes: `dist.unpackedSize` on the npm registry, for each package in our two lockfiles
- The ACP registry: https://agentclientprotocol.com/get-started/registry, its repo: https://github.com/agentclientprotocol/registry, and its list: https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json
- Anthropic, "Can customers offer Claude Code in their products?": https://code.claude.com/docs/en/legal-and-compliance
- Zed, external agents: https://zed.dev/docs/ai/external-agents
- OpenBot, Codex and custom agents: https://openbot.run/providers/codex and https://openbot.run/providers/custom-agents
- Conductor, FAQ: https://www.conductor.build/docs/faq
- Orca, README: https://github.com/stablyai/orca
- Node 26.15.1, `darwin-arm64`: https://nodejs.org/dist/v26.15.1/
