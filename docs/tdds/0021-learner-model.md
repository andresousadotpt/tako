# 0021 Learner model and brain map

**Status:** Accepted · 2026-12-28

## Context

The [learner model](../learning/model.md) is tako's memory of you: what you know, per area. The [dose grid](../loops/README.md#how-much-learning-the-dose-grid), the skill dial, practice items, the ledgers, and the [brain map](../learning/model.md#brain-map) all read from it. None of them can start before it exists.

This TDD plans the files, the rules that turn your answers into a level, and the data under the brain map. The learning gates, which ask the questions, get their own TDD (#85).

The screens it feeds:

- [Screen 3](../../design/previews/learn-a-new-codebase/3-graph.png): the graph.
- [Screen 4](../../design/previews/learn-a-new-codebase/4-repo-map.png): the repo map.
- [Screens 267](../../design/previews/learn-a-new-codebase/267-repo-map-states.png) and [268](../../design/previews/learn-a-new-codebase/268-graph-states.png): both in dark, in a narrow window, with a new repo, and with errors.
- [Screen 240](../../design/previews/ship-a-feature/240-keep-a-rule.png): **Keep this rule?**, and the menu on a line you select.
- [Screen 241](../../design/previews/repos-and-settings/241-reset-the-learner-model.png): **Reset** in Settings.
- [Screen 20](../../design/previews/progress/20-progress.png): the ledger on the Progress page.

What's decided already:

- The model is plain files in `~/.tako`, and only `takod` writes it ([ADR 0005](../adrs/0005-storage-search.md), [ADR 0010](../adrs/0010-agent-context.md)).
- The repo's part is in `~/.tako/repos/<repo ID>/areas.json`. The rest is in `~/.tako/learner/` ([TDD 0003](0003-storage.md#tako)).
- The brain map works without embeddings. Concepts link through the Scribe's tags ([ADR 0005](../adrs/0005-storage-search.md#brain-map-without-embeddings)).
- tako reads a prompt with fixed rules, not with a model ([Read the prompt](../loops/README.md#read-the-prompt)).

## Goals

- You can open the files and see why tako thinks you know something.
- The same answers always give the same level. No model decides it.
- A skip never lowers a level.
- The brain map opens in under 100 ms with 128 repos, from data `takod` already has.
- No code, no answer, and no question text in the model's files.

## Non-goals

- **Guessing what you know from git history.** A new repo starts in fog, as [Onboarding](../product/onboarding.md) says. Commits can hold code that an agent wrote under your name. **I already know this** covers what you knew before tako.
- **Code you write in another editor.** tako sees only what you save in its own editor.
- **The questions:** their text, their timer, and when they show. #85 plans them.
- **When practice items come back.** FSRS decides that, in #56.
- **A model of your team.** Sharing needs a server.

## Design

```text
  the gates (#85) ─┐
  practice (#55) ──┤  record      ┌────────────────┐ count  ┌───────────┐
  the Diff tab ────┼────────────▶ │  events.jsonl  │ ─────▶ │ the model │ ─▶ dose grid, dial
  the editor ──────┤              │  append only   │        │ in memory │ ─▶ brain map, ledgers
  merged work ─────┘              └────────────────┘        └───────────┘ ─▶ areas.json, to read
                                    the Scribe's tags ──▶ areas.json, concepts.json
```

Everything tako learns about you is one line in a log. The levels, the ledgers, and the numbers are counted from it. So a better rule later can count the same log again, and screen 3's **Replay this week** needs no other data.

### Parts

All in `crates/takod/src/learner/`:

| Module         | Job                                                                            |
| -------------- | ------------------------------------------------------------------------------ |
| `events`       | The log: append a line, read it at start                                       |
| `level`        | Turn a file's or a concept's answers into its level, its dial, and its numbers |
| `areas`        | A folder's level from its files. Reads and writes `areas.json`                 |
| `concepts`     | The concepts and their other names. Finds the ones a prompt names              |
| `tags`         | Which file is about which concept, and the names nearest to a task's files     |
| `ledgers`      | Black boxes, learning debt, and the delegation ratio                           |
| `follow_git`   | Follow moved and rewritten files when `HEAD` changes                           |
| `lines`        | Lines of code per file, kept in the cache                                      |
| `counter`      | When to count lines again, one repo at a time                                  |
| `folders`      | Each folder's level, size, and newest change, from its files                   |
| `map`          | The repo map: the boxes and the rows of one folder                             |
| `graph`        | The graph: the nodes, the links, and the bridges                               |
| `imports`      | Which files on the graph import each other                                     |
| `recent_repos` | Which repos you worked on, and which ones the graph shows                      |
| `replay`       | What moved a level in the last 7 days                                          |

### Data

```text
~/.tako/
├── learner/
│   ├── concepts.json       every concept: its name, one line about it, and its other names
│   ├── events.jsonl        answers with no repo, like a question about OAuth
│   └── unclear.json        your last line of a learning session, as a pointer to its note (TDD 0028)
└── repos/<repo ID>/
    ├── events.jsonl        what you answered, read, and wrote in this repo
    ├── areas.json          each file's concepts, and its numbers for you to read
    └── knowledge.md        the repo's business knowledge
```

**An event** is one line of JSON:

```json
{
    "at": "2026-12-28T10:04:00Z",
    "kind": "answered",
    "question": "guess",
    "ability": "reading",
    "outcome": "right",
    "confidence": "certain",
    "seconds": 21,
    "files": ["src/sync/client.ts"],
    "concepts": ["retries"],
    "session": "add-retry",
    "session_made_at": "2026-12-28T09:58:12Z",
    "task": "task-2"
}
```

| `kind`      | When                                                                            | Extra fields                                              |
| ----------- | ------------------------------------------------------------------------------- | --------------------------------------------------------- |
| `answered`  | You answered a question                                                         | `question`, `ability`, `outcome`, `confidence`, `seconds` |
| `gap`       | You pressed **Don't know**, or the time ran out                                 | `question`, `ability`, `seconds`                          |
| `skipped`   | You skipped a question, a review, or a blank                                    | `question`, `debt`, `how`, `seconds`. See below           |
| `cleared`   | You explained the code back                                                     | `debt`                                                    |
| `not_asked` | tako didn't ask you a question. See [Friction](0022-learning-gates.md#friction) | `question`                                                |
| `read`      | You read a file's diff, or the file                                             |                                                           |
| `wrote`     | You saved lines of your own in tako's editor                                    | `lines`                                                   |
| `shipped`   | An arm's change to the file reached your branch or your folder                  | `lines`, `by`, `learning_off`. See below                  |
| `you_know`  | You pressed **I already know this**                                             | `undo`, when you take it back                             |
| `changed`   | Someone rewrote more than half of the file                                      |                                                           |
| `moved`     | The file got a new name                                                         | `to`                                                      |

- **An event names files, never a folder.** A guess about a change counts for the files that change touched, 10 at most: the ones with the most changed lines. A question about no file names only concepts.
- **A hop of a [trace](0029-trace.md#a-hop)** is a question too: its `question` is `trace`, and its event names the one file of the hop.
- **A question in a task names concepts too:** those of its first file, from `areas.json`.
- **`outcome`** is `right`, `close`, or `wrong`.
- **A skip** has a `debt`: an ID, but none for a flash round. `how` is `skipped`, `peeked`, `handed_back`, `learning_off`, or `not_checked`. `seconds` is there when no answer of the same question has them.
- **`by`** says how code shipped: `pull_request` or `your_folder`. `learning_off` is there when the dial was on Ship, or the loop has `learning: none`.
- **`session_made_at`** tells two sessions with the same name apart. A session made before tako saved this time has none.
- **No text of yours.** A path or a concept's name goes through the redaction first, like every path in `takod`.
- **`areas.json`** holds the concepts of each file, and the last commit `follow_git` read. It also has the numbers of each file, so you can read them. `takod` never reads the numbers back: it counts them from the log.
- **You change a file by hand?** `takod` reads the log again when it changes. It skips a line it can't read, and says so in its own log.
- **Size:** a line is about 300 bytes. 30 events a day are 3 MB a year.

### Levels

Each file and each concept has a level from 0 to 5: the dots in screens 3 and 4.

| Level | The map says  | [Apprenticeship](../learning/science.md#cognitive-apprenticeship) |
| ----- | ------------- | ----------------------------------------------------------------- |
| 0     | Never read    | The agent does it and explains                                    |
| 1     | Getting there | The agent does it and explains                                    |
| 2     | Getting there | You do a part, with hints                                         |
| 3     | Getting there | The agent leaves blanks                                           |
| 4     | You know it   | You explain it back                                               |
| 5     | You know it   | You do it alone                                                   |

What moves it:

| What happened                       | Level                                  |
| ----------------------------------- | -------------------------------------- |
| Right, and fairly sure or certain   | Up one                                 |
| Right, but guessing                 | Up one, until 2                        |
| Close                               | Up one, until 3                        |
| Wrong                               | Down one, never below 1                |
| You read it                         | At least 1                             |
| You wrote 10 lines or more yourself | Up one, until 3                        |
| **I already know this**             | At least 4, with a check after 30 days |
| A gap or a skip                     | No change                              |

- **One step per task at most,** up or down. Ten easy questions in one task don't make you an expert. When a task has answers both ways, the last one counts. An answer wins over lines you wrote. Things with no task, like a flashcard, count once per day.
- **Small edits add up:** 10 lines in one task count, also when you saved them in three parts.
- **A gap in an area you know** makes its [check](#knowledge-fades) due now. So the next task there asks you again, and your level stays.
- **Files you wrote** more than half of, by lines, say "You wrote most of it" on the map.

A simulation ran the rule 5,000 times for four kinds of people, with 40 tasks each:

| Someone who                                        | Tasks to reach level 4 | Share of the time at 4 or 5 |
| -------------------------------------------------- | ---------------------- | --------------------------- |
| Knows the area: 85% right, 10% close               | 4                      | 90%                         |
| Is getting there: 55% right, 20% close             | 8                      | 53%                         |
| Is new: 25% right, 25% close, and mostly guessing  | More than 40           | 4%                          |
| Picks at random from 4 answers, and says "certain" | More than 40           | 3%                          |

The people are made up `[AI INFERRED]`. The simulation shows only that the rule tells them apart after a few tasks.

### Folders, repos, and the dose grid

- **On the map,** a folder's level is the average of its files, weighted by lines and rounded down. Files you never touched count as 0. "You know 58% of it" is the share of lines in files at level 4 or 5.
- **For the dose grid,** only files with an event count, and each file counts the same. If every file counted, a folder with 200 files would stay "new" for months, even when you know the part you work in.
- **You know it** when that average is 4 or more, and no check is due. Everything else is new. No events: new.
- **No area in the prompt:** the files with an event in the last 30 days.
- **No repo and no folder of yours:** the concepts whose names are in the prompt. None: new.

`Found.known` in the plan already has a place for the answer. Today it's always "new" ([TDD 0001](0001-token-use.md)).

### Knowledge fades

An area at level 4 or 5 gets a check after 90 days with no right answer. A right answer after that doubles the wait, up to a year. A right guess you were only guessing at proves nothing, so it doesn't move the check.

The check isn't a new kind of question. When it's due, the dose grid treats the area as new, so your next task there asks for a light prediction. The map keeps your level and says "Last proven in September".

When someone rewrites more than half of a file, its check is due now. `takod` sees that with `git diff --numstat -M` from the last commit it read to `HEAD`. The same command finds moved files. A repo you know nothing about gets no `areas.json`, so the first time, `takod` starts from the commit of its last line count.

### The skill dial

The dial says how big a [blank](../learning/model.md#the-skill-dial) the Writer leaves:

| Dial   | The blank                                    |
| ------ | -------------------------------------------- |
| None   | Nothing. The Writer does the whole task      |
| Small  | One function or one test                     |
| Medium | Two or three functions, or a test file       |
| Large  | One whole step of the plan, except its tests |

- **By level:** none at 0, 4, and 5. At 0 you first see an example. From 1 to 3, it starts at small.
- **A blank you fill** moves it one up. One you hand back or get wrong moves it one down, never below small.
- It's counted per file, from your blanks in the log. A task uses the smallest dial of the files it touches. Files at level 0, 4, or 5 don't count. If no file is left, the Writer leaves nothing.

### Three abilities

Each answer counts for one of the [three abilities](../learning/model.md#three-abilities):

| Ability       | Questions that count                                                                                                                            |
| ------------- | ----------------------------------------------------------------------------------------------------------------------------------------------- |
| Understanding | How you would do it, explain it back, a flashcard, judgment ("which fix is safer?"), a blank, extending a function, and the no-AI drill         |
| Reading       | Which files a change touches, predict the output, trace the code, a Parsons problem, "break it", and "This changed. What do you think changed?" |
| Debugging     | Your hypothesis in the debug loop, the cause of an error, and fixing a planted bug                                                              |

- **Per ability:** the share right of your last 10 answers. Close counts as half.
- **The weakest** is the one with the lowest share. An ability with fewer than 3 answers comes first, since tako doesn't know it yet.
- A wrong hypothesis lowers debugging, and the area's level. Understanding and reading keep their numbers.

### Calibration

For each of the three confidences, the share right of your last 20 answers. In one area and over all of them. The app says it in words: "When you say you're certain, you're right 55% of the time." It says nothing before 5 answers. There's no single score: you can't act on one.

### Ledgers

All three are counted from the log.

- **Black box ledger:** files that shipped and that you never looked at. It shows how often arms changed the file, and since when. A file leaves the ledger when you answer about it, read it, write in it, or click **I already know this**. A gap or a skip leaves it there.
    - **For a pull request,** what you did earlier in the same session counts too. You read the diff before you open the pull request.
    - **For your own folder,** only what you do after the change counts.
- **Learning debt:** `skipped` events with no `cleared` one. The row says what you skipped and where. [TDD 0027](0027-progress.md#what-clears-an-item) says what clears one. A skip in two repos is one row. When a file moved, the row has its new name.
- **Delegation ratio:** in the last 90 days, the share of tasks in an area where you answered or wrote something. `learner.area` sends it.

**Read** has an exact meaning, so the ledger is honest. A file counts as read when its diff or its text was on your screen, in the window in front, for one second per 5 changed lines. At least 3 seconds, at most 30. In the editor, a file with no changes needs the time for all its lines. The app counts the time and sends `learner.read` once for each version of the file. `takod` keeps one line when you read the same file twice in a row.

**Wrote** counts the lines you added since the last save, once you save. Lines you took from a ghost prediction don't count. Neither do renames, quick fixes, and formatting. The app sends `learner.wrote`.

**Shipped** is when tako pushes the pull request you approved, or when the arm's turn ends in a [folder of yours](0017-no-repo.md).

### Concepts and bridges

The Scribe tags files with concepts. It gets one tool on tako's MCP server ([TDD 0007](0007-mcp.md#takos-mcp-server)), which only its token allows:

| Tool          | Fields                                              | What `takod` does                                                               |
| ------------- | --------------------------------------------------- | ------------------------------------------------------------------------------- |
| `concept_tag` | `name`, `about` (one line), and `files` (at most 5) | Finds the concept by its name or other names, or makes it. Adds it to each file |

- **Same concept, same name.** "OAuth", "oauth", and "o-auth" must be one node. `takod` compares names with no case, spaces, or hyphens. The tool's text lists the 30 concepts nearest to the task's files, so the Scribe picks from them first.
- **You can fix it.** `concepts.json` has a list of other names. Move one there, and the two become one.
- **A concept's level** comes from the answers that name it, in all repos.
- **A bridge** goes from a concept at level 4 or 5 to a file with the same concept at level 0. The graph shows at most 3: the ones in repos you worked on last.
- **It's a proposal, not a write.** `takod` checks the name's length, redacts it, and drops files that aren't in the repo. In a task with two repos, it looks in the arm's own repo first. A concept with no file is fine, like a topic with no repo. It also drops files in the session's [scratch folder](0017-no-repo.md#a-session-with-no-folder), because they go away with the session.
- **A file you broke by hand stays as it is.** `takod` can't count `concepts.json` or a tag again, so it never writes over a file it can't read.

`learner_get` ([TDD 0007](0007-mcp.md)) takes a path or a concept. It returns the level in words, the weakest ability, the last proven date, and a file's concepts. Every arm can call it, so the Coach asks at your level.

### Business knowledge

`knowledge.md` is a Markdown list, one line per rule, with the date tako added it. You can edit it. tako only adds lines at the end.

- **Pin:** select any text in the thread, right-click, then **Keep this**. The same card shows under that message.
- **The card:** you can change the words and pick the repo first. Then the [secrets check](../adrs/0014-trust-sandbox.md) runs. A line with a secret isn't kept until you take it out. After **Keep it**, you can open the file or **Undo**.
- **tako's offer:** when your prompt has a sentence with a rule word ("must", "never", "always", "only", "not allowed") and a word that's also in the repo's knowledge file or its docs, tako shows **Keep this rule?** under the prompt. At most one per task, and it goes away when you go on typing. `takod` reads up to 200 of the repo's Markdown files, the ones closest to the root first. It's a fixed rule, so it costs no tokens and is sometimes wrong. That's why it asks.
- **Agents get it at session start.** The first 2,000 characters go after the [context text](0007-mcp.md#context-text), only in ACP's `systemPrompt`. An agent without `systemPrompt` gets it above the first prompt, and tako leaves it out of the thread. The rest is one `search` away. It stays the same for the whole agent session, so the prompt cache keeps working. Secrets are taken out here too, since you can edit the file.
- **No scratch folder keeps rules.** It goes away with its session.

### Lines of code

The repo map draws each file by its lines. `git diff --numstat` from the empty tree to `HEAD` counts them all: 0.2 to 0.35 seconds for the 2,653 files of this repo.

- `takod` keeps the counts per commit in `~/Library/Caches/tako`. It counts again when `HEAD` moves, only for files that changed.
- **Not on the map:** binary files, lock files, and files that `.gitattributes` marks `linguist-generated` or `linguist-vendored`. Here, `Cargo.lock` would be the largest box.
- **A folder with no repo:** `takod` walks it, like [text search](0015-code-intelligence.md) does.

### Interfaces

| Method             | From  | What                                                                                                                                                                       |
| ------------------ | ----- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `learner.map`      | App   | One folder of one repo: each child's lines, level, last change, black boxes, and high stakes. With the rows of the list, filtered and sorted, and if the lines are counted |
| `learner.repos`    | App   | Every repo for the repo picker, the ones you worked on last first: if you worked on it this month, and how much of it you know                                             |
| `learner.graph`    | App   | The nodes and links for a set of repos, and the totals of the header line. Takes a repo, a time, a filter, a search, and the repos you opened                              |
| `learner.replay`   | App   | Each change of a level in the last 7 days, oldest first, with the event that moved it. At most the newest 200                                                              |
| `learner.area`     | App   | One file, folder, or concept for the card: level, abilities, last proven, where it shows up, and debt. A folder's level is the average for the dose grid                   |
| `learner.debt`     | App   | The black box ledger and the learning debt, each with its oldest first                                                                                                     |
| `learner.clear`    | App   | You explained the code of a skip ([TDD 0027](0027-progress.md#start))                                                                                                      |
| `learner.reminder` | App   | Your learning debt for one line in a session's thread, or nothing when it's not time ([TDD 0027](0027-progress.md#the-reminder))                                           |
| `learner.reminded` | App   | You saw that line, so the session never gets another one                                                                                                                   |
| `learner.know`     | App   | **I already know this**, for a file or a folder's files. With `undo`, it adds an event that cancels it                                                                     |
| `learner.read`     | App   | You read this file                                                                                                                                                         |
| `learner.wrote`    | App   | You saved this many lines of your own in this file                                                                                                                         |
| `learner.reset`    | App   | Deletes the model                                                                                                                                                          |
| `learner.state`    | App   | If tako knows anything about you. Without it, **Reset** is off                                                                                                             |
| `learner.changed`  | takod | The repos and concepts whose numbers changed. The app asks again for what it shows                                                                                         |

| Method                         | From | What                                                                                    |
| ------------------------------ | ---- | --------------------------------------------------------------------------------------- |
| `business_knowledge.list`      | App  | A repo's rules, without their dates, and the path of its `knowledge.md`                 |
| `business_knowledge.find`      | App  | The rule in a prompt you sent that's worth keeping, and its repo. At most once per task |
| `business_knowledge.keep`      | App  | Adds a line to `knowledge.md`. Error `-32040` when the line has a secret                |
| `business_knowledge.take_back` | App  | Takes out the line it just added                                                        |

Inside `takod`, the gates call one function, `learner::record(event)`. It writes the line first, then counts.

**Reset** deletes `learner/`, and `events.jsonl` and `areas.json` in every repo. Your practice items, their schedule, and `knowledge.md` stay.

### The two views

**Repo map.** The app lays out the boxes with a [squarified treemap](https://classes.engineering.wustl.edu/cse557/readings/squarified-treemap.pdf), about 60 lines of Rust. One folder at a time, at most 40 boxes. Smaller ones go in one box, "12 more".

- **Click a box** to see its card. Click a folder again to open it.
- **The list** under the boxes has a row for each file or folder where everything has one level, at most 100. The filter finds any file or folder below the one you're in.
- **Any repo works.** A repo you never opened in tako has all its boxes in fog.

**Graph.** `takod` picks the nodes, and the app places them.

- **Which repos:** the ones with a session or an event this month, 10 at most. The newest 2 are open at first, and at most 6 can be open. When you open one more, the one you opened first closes.
- **An open repo** shows its 12 files or folders with the newest events. With only one repo in the graph, it shows 36. A folder where everything has one level is one node.
- **A closed repo** is a card: "22% known · 31 areas · Open". The next 3 are names, then a count.
- **Concepts:** at most 40, the ones with the most links first.
- **Imports:** a line between two files on the graph when one names the other in an import. `takod` reads the files, 512 KB each at most, with fixed rules. You can turn the lines off.
- **Search** finds repos, files, folders, and concepts, in repos you didn't touch this month too. It opens the first 6 repos with a match.
- **So the graph stays small:** about 150 nodes with 128 repos, whatever their size.
- **Layout:** `fjadra` 0.2.1 on a background thread ([ADR 0001](../adrs/0001-app-shell.md)), from a fixed start. Then tako moves apart the nodes and names that still touch. The app keeps the positions, so a node is where you left it. New nodes start next to what they link to.
- **Replay this week** takes the events of the last 7 days. It starts with the levels of 7 days ago, and shows each change with what moved it.
- **Show me** on a bridge and **Quiz me** open a new session with the prompt in the composer. You read it, and you send it.
- **Take a 5-minute tour** does the same with the area you picked. The command palette has the same row ([TDD 0013](0013-command-palette.md#what-the-palette-lists)).

### Errors

| What fails                               | What you see                                                                            |
| ---------------------------------------- | --------------------------------------------------------------------------------------- |
| A log line `takod` can't read            | Nothing. It skips the line, keeps it in the file, and logs it                           |
| The log can't be written, like disk full | The task goes on. The map says "tako can't save what you learned" with **Ask an agent** |
| A rule can't be saved                    | The reason on the card, with **Try again** and **Ask an agent**                         |
| **Reset** can't delete a file            | The folder it's in, with **Try again** and **Ask an agent**                             |
| `concepts.json` can't be read            | "tako can't draw your brain map", with the file, **Try again**, and **Ask an agent**    |
| git can't read the repo                  | The levels stay. The map says that it can't count lines, with git's message             |
| A file is gone from the repo             | It leaves the map. Its events stay, so it comes back when you go back to an old branch  |

## Options

How to store it:

| Option                        | Verdict                                                                                  |
| ----------------------------- | ---------------------------------------------------------------------------------------- |
| **A log, and counts from it** | **Chosen.** It shows why, a new rule can count again, and the replay is free             |
| Only the numbers              | No: one bug in a rule and the truth is gone. No replay, and no "up from 48% in November" |
| SQLite                        | No: [ADR 0005](../adrs/0005-storage-search.md) keeps source data in plain files          |

How to set a level:

| Option                                                                           | Verdict                                                                                                               |
| -------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------- |
| **Steps up and down**                                                            | **Chosen.** You can check it by hand, and it works from the first answer                                              |
| [Elo](https://www.fi.muni.cz/~xpelanek/publications/umuai-adaptive-practice.pdf) | No: it needs the difficulty of each question. It learns that from many answers, and tako asks you most questions once |
| Bayesian knowledge tracing                                                       | No: it says only "learned" or "not learned" `[AI INFERRED]`, and you can't check its numbers by hand                  |
| Ask a model                                                                      | No: it costs tokens, and the same answers could give two levels                                                       |

How the Scribe tells tako:

| Option                         | Verdict                                                                         |
| ------------------------------ | ------------------------------------------------------------------------------- |
| **A tool, for its token only** | **Chosen.** `takod` checks the fields, and the agent sees an error and fixes it |
| JSON at the end of its answer  | No: it shows in the thread, and a broken one is lost                            |

## Checks

- **Speed:** `takod` counts the log once at start and keeps the model in memory. 100,000 events must load in under 300 ms. `learner.map` answers in under 20 ms, and `learner.graph` in under 50 ms. On 2026-12-31, with 128 repos of 2,000 files, a release build took 122 ms for the log, 8 ms for the map, 45 ms for a graph of 10 repos, 38 ms for a search, and 21 ms for the repo picker's numbers. Counting lines never blocks a request: the map shows the last counts, and new ones come with `learner.changed`.
- **CPU:** line counts run one repo at a time, and only for repos you open or worked on this month. A folder with no repo is counted at most once every 10 seconds.
- **Privacy:** nothing leaves your Mac on its own. An agent learns your level only when it calls `learner_get`, which it can do without asking you. `knowledge.md` goes to your agents, as [Learner model](../learning/model.md#business-knowledge) says.
- **Security:** the Scribe reads code, so its tags are untrusted text. `takod` limits, redacts, and shows them as plain text. A repo's file can't write events.
- **Tests:**
    - **Unit:** each row of the level table, one step per task, the dial, the abilities, the checks with a fake clock, and each ledger.
    - **Property:** the same log always gives the same model, and a level never leaves 0 to 5.
    - **Socket:** an answer changes the numbers and sends `learner.changed`. A wrong hypothesis lowers debugging only. Reset leaves items and `knowledge.md`.
    - **Git:** a moved file keeps its level. A rewritten one gets a check.
    - **Size:** 128 repos and 100,000 events, inside the times above.

## Plan

1. **The log and the levels:** `events`, `level`, `areas`, and `learner.area`. The dose grid reads the level (#52).
2. **Read, wrote, and shipped,** then the ledgers and `learner.debt` (#52).
3. **Business knowledge:** the file, the context for agents, and **Reset** in Settings (#52). Compare it side by side with screens 240 and 241.
4. **Concepts:** `concept_tag` and `learner_get` (#52). The Scribe uses it once #53 starts it.
5. **The repo map:** `follow_git`, `lines`, `learner.map`, and screen 4 (#60).
6. **The graph:** `learner.graph` and screen 3 (#60).
7. **Side-by-side check** of screens 3, 4, 267, and 268, in light and dark, with `make previews`.

## Open

- **The numbers** in Levels, Knowledge fades, and Read are starting points `[AI INFERRED]`. The log keeps every answer, so they can change after real use without losing anything.

What @andresousadotpt decided on 2026-12-31:

- **Screens [267](../../design/previews/learn-a-new-codebase/267-repo-map-states.png) and [268](../../design/previews/learn-a-new-codebase/268-graph-states.png)** show the states that screens 3 and 4 leave out.

What @andresousadotpt decided on 2026-12-28:

- **A new repo starts in fog.** tako doesn't guess from git history.
- **A skip or a gap never lowers a level.**
- **Reset** keeps your practice items and business knowledge.
- **The Scribe gets a tool of its own** to tag files.
- **`learner_get` never asks for permission,** because it only reads.
- **Screens 240 and 241** are approved.

## Sources

Read on 2026-12-28.

- Elo and Bayesian knowledge tracing in practice apps, Pelánek and others: https://www.fi.muni.cz/~xpelanek/publications/umuai-adaptive-practice.pdf
- Squarified treemaps, Bruls, Huizing, and van Wijk, 2000: https://classes.engineering.wustl.edu/cse557/readings/squarified-treemap.pdf
- `fjadra` 0.2.1, 2024-12-11: https://crates.io/crates/fjadra
- `linguist-generated` and `linguist-vendored`: https://github.com/github-linguist/linguist/blob/main/docs/overrides.md
- `git diff --numstat` and `-M`: https://git-scm.com/docs/git-diff
