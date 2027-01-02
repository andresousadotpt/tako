# Overview

tako is a desktop workspace for coding agents. Several agents ("arms") work in parallel, so you ship more. While they work, tako turns the work into knowledge you keep.

## How it works

1. You open a [session](product/sessions.md) in one or more folders, and say what you want.
2. tako picks a [loop](loops/README.md) for the task, like feature or debug.
3. While the [arms](product/arms.md) work, you make a quick guess about the result.
4. tako shows your guess next to what the arms did.
5. What surprised you comes back later as [practice](learning/practice.md).

## Principles

- **You stay the brain.** Arms do the work. You understand what shipped.
- **Learning is part of the work, not a tax on it.** You predict while arms run, then compare.
- **Useful first.** tako is a good agent workspace even with learning turned down.
- **Simple beats clever.** Short, plain text everywhere (ISO 24495-1). Less is more.
- **Bring your own agents.** tako works with Claude Code, Codex, and others, and follows open standards.

## What tako does

For anyone who uses tako. Read it from top to bottom. When a word is new to you, look it up in the [glossary](../GLOSSARY.md).

### Start here

| Page                                | What you learn                                            |
| ----------------------------------- | --------------------------------------------------------- |
| [What tako is](product/README.md)   | What it's for                                             |
| [Onboarding](product/onboarding.md) | What you see the first time, and what tako asks macOS for |
| [Glossary](../GLOSSARY.md)          | Every tako term, A to Z                                   |

### The basics

| Page                              | What you learn                                                      |
| --------------------------------- | ------------------------------------------------------------------- |
| [Sessions](product/sessions.md)   | Work in one folder, in several, or in none, and where files live    |
| [Arms](product/arms.md)           | Who does the work, and how to make your own                         |
| [Workspace](product/workspace.md) | The rest of the app: editor, terminal, git, gates, skills, and more |

### Loops

| Page                     | What you learn                                                      |
| ------------------------ | ------------------------------------------------------------------- |
| [Loops](loops/README.md) | How work turns into learning: the base loop, then one page per loop |

### Learning

| Page                           | What you learn                                                |
| ------------------------------ | ------------------------------------------------------------- |
| [Learning](learning/README.md) | What tako keeps, how you practice, and the research behind it |

### Bots

| Page                           | What you learn                                  |
| ------------------------------ | ----------------------------------------------- |
| [Bots](product/bots/README.md) | Give work to an assistant that runs without you |

### Make it yours

| Page                                    | What you learn                        |
| --------------------------------------- | ------------------------------------- |
| [Settings](product/settings.md)         | Your defaults, and what each one does |
| [Integrations](product/integrations.md) | Other apps tako will connect to       |

## How tako is built

For anyone who wants to know why tako works this way, or wants to change it. Start with the ADRs. Read a TDD when you need its part.

### Decisions

| Page                   | What you learn                                 |
| ---------------------- | ---------------------------------------------- |
| [ADRs](adrs/README.md) | What we chose, what else we looked at, and why |
| [RFCs](rfcs/README.md) | Proposals that needed feedback first           |
| [TDDs](tdds/README.md) | How each part is built                         |

### Design

| Page                          | What you learn                           |
| ----------------------------- | ---------------------------------------- |
| [Design](../design/README.md) | Every screen, and the idea behind the UI |

### Code

| Page                                 | What you learn                              |
| ------------------------------------ | ------------------------------------------- |
| [Crates](../crates/README.md)        | What each crate does, and how to build them |
| [Scripts](../scripts/README.md)      | What the `make` targets and CI run          |
| [Docs site](../site/README.md)       | How this site is built from the docs        |
| [Fonts](../assets/fonts/README.md)   | The fonts tako ships, and their licenses    |
| [Faces](../assets/faces/README.md)   | The faces a bot can have                    |
| [Models](../assets/models/README.md) | The model files tako hosts                  |
| [Spikes](../spikes/README.md)        | Throwaway tests, and what they showed       |

### Planning

| Page                           | What you learn                                |
| ------------------------------ | --------------------------------------------- |
| [Planning](planning/README.md) | What can go wrong, and what isn't decided yet |

### Contributing

| Page                               | What you learn                             |
| ---------------------------------- | ------------------------------------------ |
| [Contributing](../CONTRIBUTING.md) | Build tako, run it, and open a PR          |
| [Rules](../AGENTS.md)              | The rules every person and agent follows   |
| [Checks](../.github/about.md)      | What CI runs, and the settings of the repo |
| [Security](../SECURITY.md)         | How to report a security problem           |
