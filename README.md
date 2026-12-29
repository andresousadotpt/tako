<p align="center">
  <img src="assets/logo/tako.svg" alt="tako" width="128" height="128">
</p>

<h1 align="center">tako</h1>

<p align="center">
  <strong>Eight arms, one brain: yours.</strong><br>
  A desktop agent workspace that helps you ship more while you keep learning.
</p>

<p align="center">
  <img alt="Status: early development" src="https://img.shields.io/badge/status-early%20development-1C4D8D?style=flat-square">
  <img alt="Platform: macOS" src="https://img.shields.io/badge/platform-macOS-262628?style=flat-square">
</p>

> [!WARNING]
> tako is still in development. It isn't stable, and it isn't ready to use, in production or anywhere else. Anything can change or break, and some security problems aren't fixed yet.

---

## What is tako?

Most agent tools optimize for speed. You give an agent a task, take the diff, and go to the next one. You ship faster, but you learn less, and over time you understand less of your own code.

tako does both. It runs several agents in parallel, so you deliver **faster and more**. And it turns that work into knowledge you keep: what changed, why it works, and what's worth remembering.

**Learn, deliver, or both.** You choose each time:

- **Deliver** a change in your repos, with or without learning from it.
- **Learn** a repo you have, or one topic inside it.
- **Learn** a topic that has nothing to do with your code.

## How it works

- **Arms do the work.** Each arm is an agent with one job: split the task, read the repo, research, write, test, review. They run in parallel. → [Arms](docs/product/arms.md)
- **You predict, then compare.** While arms work, you make a quick guess. Then tako shows your guess next to the result. This is where you learn. → [Loops](docs/loops/README.md)
- **tako remembers you.** Agents remember the code. tako remembers what _you_ know, and where your code is a black box to you. → [Learner model](docs/learning/model.md)
- **Practice that builds understanding.** Quizzes, code tracing, coding exercises, and flashcards, made from what you got wrong or didn't know, with sources. → [Practice](docs/learning/practice.md)
- **Bring your own agents.** Works with Claude Code, Codex, and others. Reads skills and rules in open formats, like `AGENTS.md` and `SKILL.md`. → [Workspace](docs/product/workspace.md)

Read more on the [docs site](https://andresousadotpt.github.io/tako/): what tako does, the [learning science](docs/learning/science.md) behind it, and [every decision](https://andresousadotpt.github.io/tako/decisions/) with its reasons. The [glossary](GLOSSARY.md) explains every tako term.

## Preview

These are design mockups. The app isn't finished yet. See all screens in [design/](design/README.md).

<p align="center">
  <img src="design/previews/ship-a-feature/1-workspace.png" alt="The workspace: a session with two repos, the plan, the arms, and a quick guess while the diff stays hidden">
  <br><em>Arms work across two repos. The diff stays hidden until you guess.</em>
</p>

<table>
  <tr>
    <td width="33%"><a href="design/previews/ship-a-feature/2-compare.png"><img src="design/previews/ship-a-feature/2-compare.png" alt="Compare: your guess next to what the arm did"></a></td>
    <td width="33%"><a href="design/previews/learn-a-new-codebase/3-graph.png"><img src="design/previews/learn-a-new-codebase/3-graph.png" alt="Brain map: a graph of what you know across repos"></a></td>
    <td width="33%"><a href="design/previews/practice-and-learning/17-practice.png"><img src="design/previews/practice-and-learning/17-practice.png" alt="Practice: flashcards, code tracing, and other formats from your own code"></a></td>
  </tr>
  <tr>
    <td align="center"><em>Compare: your guess next to the result</em></td>
    <td align="center"><em>Brain map: what you know, and what you don't</em></td>
    <td align="center"><em>Practice, made from your own code</em></td>
  </tr>
</table>

## Status

There is nothing to install yet.
Star or watch the repo to get updates.

## Contributing

To build tako and open a PR, see [CONTRIBUTING.md](CONTRIBUTING.md).

## Security

Until the first release, report a security problem in a public issue. [SECURITY.md](SECURITY.md) says how.

## License

[MIT](LICENSE).

## Why "tako"?

_Tako_ (たこ) is Japanese for octopus. Octopuses are curious, they learn by exploring, and most of their neurons are in their arms. Each arm works partly on its own while the brain coordinates.

That is the idea behind tako. The arms do the work, and you stay the brain.
