# 0029 The trace

**Status:** Accepted · 2027-01-01

## Context

In the [Explore loop](../loops/explore.md), you follow one real path through code you don't know, and guess where it goes next. When this TDD was written, tako had no such step. The loop made a map in words and a plan, and the rest was up to you.

This TDD plans the trace, and the learning session around it. It's step 9 of [TDD 0028](0028-learning-session.md#plan) (#58). It builds on the steps of that session, the [brain map](0021-learner-model.md#the-two-views), and the tools that arms call ([TDD 0019](0019-arms-and-loops.md)).

**The screens:**

- [Screen 16](../../design/previews/practice-and-learning/16-learning.png) shows one moment of the trace, in an older look.
- [Screen 272](../../design/previews/practice-and-learning/272-trace.png) draws it again in today's look, with the states that screen 16 leaves out.

## Goals

- You trace a path of 3 to 6 hops, and `takod` checks each one without a model.
- The app never gets a hop's answer before you find it or ask for it.
- What you found lights up in the brain map.
- It works across the repos of a session.
- A hop never costs an agent turn, unless you ask the Reader something.

## Non-goals

- **A path that tako finds on its own.** Calls that go through a router, a queue, or the network don't show in an import. The Reader reads them.
- **Running the code** to see its path.
- **Learning tests,** step 6 of the [Explore loop](../loops/explore.md). You can write one as your first small change.
- **A new pick.** The pick still starts the Learning loop.
- **The tour in the brain map.** **Take a 5-minute tour** stays a prompt in a new session: 5 minutes are too short for six steps.

## Design

The Reader makes the map and picks the path, in the turn it has today. Then `takod` runs the trace from that data.

### When it runs

An Explore loop is a learning session, so it gets the steps on top, the time limit, and the close. Your prompt is the goal, and it starts with 25 minutes.

**With the learning dial on Ship,** it isn't one. You get the map in words and the plan, as today.

```yaml
name: explore
shown_name: Explore
intent: explore
stages:
    - stage: predict
      question: Where does a request come in?
    - stage: read
      arms: [reader]
    - stage: pretest
    - stage: trace
    - stage: compare
    - stage: explain
    - stage: due
    - stage: close
    - stage: plan
      arms: [splitter]
    - stage: keep
```

- **`trace` is a stage that tako runs,** like `pretest`. It waits for you, and outside a learning session the runner passes through it. It needs a line in [ADR 0024](../adrs/0024-arm-and-loop-files.md#loop-file).
- **`compare` moves after the trace,** because it gives the path away.
- **`plan` moves to the end.** The Splitter then knows what you found and what's still unclear. It plans your next sessions.
- **A loop file of your own** gets the trace with a stage named `trace`. The arms in the last stage with arms before it get `map_set`.

### The map

The Reader gets one new tool, `map_set`, and calls it once:

| Field          | What                                                                             |
| -------------- | -------------------------------------------------------------------------------- |
| `files`        | 4 to 10 files that matter for your goal: `repo` and `path`, in the order to read |
| `follow`       | The path in one sentence, like "Follow a write from the client to the database"  |
| `hops`         | 3 to 6 hops: `repo`, `path`, `line`, `name`, `question`, and `hint`              |
| `first_change` | A small change near your goal, with a low risk, in one sentence. You do it after |

`takod` refuses the map, with the reason, when:

- a file isn't there, or a rule keeps it from agents,
- a hop's file isn't in `files`,
- the hop's `line` doesn't hold its `name`,
- a `question` or a `hint` has the name or the file of its own hop, or of a later one, in it,
- `follow` names a file of a hop, or two hops in a row are in the same file.

The Reader then fixes it and calls again. With no map after its turn, the trace says so, and you go on.

**What the app draws:**

- **A column for each repo,** with its files in the order the Reader gave.
- **An arrow** for each hop you found.
- **A thin line** between two files when one imports the other. It comes from `imports::between`, as in the brain map's graph.
- **Three colors:** you traced it, you knew it before (level 4 or 5), or still in fog.
- **No sign of the next hop.** Screen 16 has an empty box in its place, which shows where it is. Here, a **?** hangs on the last hop so far, and goes while you have a file picked.

### A hop

1. The row asks the Reader's question, like "Where does it compare versions?"
2. You look in the code. A click on a file opens a card with its lines, **Read it**, and **It's here**. Read it opens the editor.
3. **It's here** is your answer. You can also type it: a file on the map, or the name of a hop, counts as an answer. Any other text goes to the Reader, as in each session: `task.trace` says that it's no answer, and the app sends it as a message. In a narrow window, **It's here** takes you back to the thread.
4. `takod` compares the file with the hop. The name and the line don't have to match.

| You                       | What happens                          | In the learner model      |
| ------------------------- | ------------------------------------- | ------------------------- |
| Find it at once           | Next hop                              | `answered`, right         |
| Find it with a hint       | Next hop                              | `answered`, close         |
| Miss once                 | "Not in sync/queue.ts." You try again | Nothing yet               |
| Find it on the second try | Next hop                              | `answered`, close         |
| Miss twice                | tako shows it, and you go on          | `answered`, wrong         |
| Press **Show me**         | tako shows it, and you go on          | `gap`                     |
| Press Esc                 | The rest of the path shows            | `skipped`, without `debt` |

- Each event has `question: trace` and the ability Reading, and names the hop's file in its own repo. So levels move as for any answer.
- It has no "how sure", because that would be one more click for each hop. So a right hop counts like "fairly sure".
- **The Reader's thread is hidden** until the trace is over. When you ask it something, its answer shows, and its prompt tells it not to give the next hop away.
- **Esc** closes the card of a file first. It skips the rest only when the message box is empty.

### Your guess

The goal card shows your first guess. So the card over the message box goes when the trace starts.

The Coach writes the pretest, and gets the path and your first guess too. Its tool `pretest_ask` takes one more field, `about_the_guess`: the hop that speaks the most against your guess, and one short sentence on what it shows, like "The route reads a version number, not a timestamp." With no such hop, the Coach leaves it out. `takod` refuses a question of the pretest whose source is the line of a hop, because its answer gives the hop away.

The app puts its own words around that sentence:

- **Once you found that hop:** "Your guess may be off: the route reads a version number, not a timestamp. Keep going and see."
- **At the end:** your guess again, and the sentence after it.

After the trace, the Coach says how right your guess was, and asks the explain back question in the same turn.

### The end

- **After the last hop,** you see how many you found, and **Go on**.
- **When the time is up,** you finish the open hop, and the rest of the path shows, as with a skip. Then the explain back and the close are left, as in the Learning loop.
- **The topic** of the session gets the files of the hops, for the explain back and the due items. A topic has one repo: its own, or the repo of the first hop.
- **Done** has one more button, **Start it**. It opens a new session with the same folders and the first small change in the message box. You send it.

### What the screens don't show

The app follows screen 272. Screen 16 is older: its **Topic** and **Due items** steps, **End session**, and the colored columns are gone, and **After the trace** is in the thread. Three small states are on neither screen. @andresousadotpt accepted them on 2027-01-01:

- **A hop you found on the second try** says "on the second try" at its right.
- **A hop that tako showed** lights up on the map like one you found. Its row has a dash and says "tako showed it".
- **A file that's gone** says "This file is gone." in its card.

### Parts

| Part           | Where                                | Job                                             |
| -------------- | ------------------------------------ | ----------------------------------------------- |
| `explore.yaml` | `crates/takod/loops/`                | The stages above                                |
| `trace`        | `crates/takod/src/learning_session/` | The map, the open hop, your answers, the events |
| `typed_hop`    | `crates/takod/src/learning_session/` | Your text, as a file or a name on the path      |
| `map`          | `crates/takod/src/mcp/`              | `map_set` and its checks                        |
| `trace`        | `crates/protocol/src/`               | The messages                                    |
| `trace`        | `crates/app/src/learning_session/`   | The goal card, the hops, and the end            |
| `map`          | `crates/app/src/side_pane/`          | The **Map** tab                                 |

### Messages

| Message        | What it does                                                                                          |
| -------------- | ----------------------------------------------------------------------------------------------------- |
| `task.trace`   | Your answer: a file, **Hint**, **Show me**, skip, or go on                                            |
| `task.changed` | Carries the map, the hops you found, the open question, its hint once you asked, and a file you tried |

`takod` keeps the other hops in the run's file, like the right choice of a pretest. So a restart comes back to the open hop.

### Errors

| What happens                                | What you get                                                  |
| ------------------------------------------- | ------------------------------------------------------------- |
| No map, or no path in it                    | "The Reader found no path to follow this time." and **Go on** |
| The session has no folder                   | The same. The Explore loop needs code                         |
| A file of the map is gone when you click it | The card says so. **It's here** still works                   |
| The Coach isn't ready                       | No pretest and no line about your guess. The trace runs       |

## Options

| Option                                      | Verdict                                                            |
| ------------------------------------------- | ------------------------------------------------------------------ |
| **The Reader gives the whole path at once** | **Chosen.** Each answer is instant, and costs nothing              |
| An arm checks each hop                      | No: a turn for each click, and you wait                            |
| **You click a file, then say it's here**    | **Chosen.** You can read the file first, and a wrong click is free |
| One click is your answer                    | No: you couldn't look before you answer                            |
| You pick from 3 choices                     | No: that's the pretest. Here you look in the code                  |
| **Each Explore loop is a learning session** | **Chosen.** Its steps are learning. Ship gives you the short form  |
| A switch in the pick                        | No: one more choice, and you'd have to know both loops             |
| **The plan at the end**                     | **Chosen.** It knows what you found                                |
| No plan                                     | No: the Explore loop is for more than one session                  |
| The plan before the trace, as today         | No: you'd wait for two arms before you do anything                 |

## Checks

- **Speed:** an answer shows in under 100 ms. `takod` reads the imports once, when the map comes.
- **Cost:** the trace adds no turn. The steps around it do: the Coach asks the pretest and checks your explain back, as in the Learning loop. The tests count the turns.
- **Privacy:** what you type as an answer stays on your Mac. What you ask goes to the Reader.
- **Security:** the map's text comes from an arm. It has a length limit, has its secrets removed, and shows as plain text.
- **Tests,** at the levels of [TDD 0004](0004-tests.md#levels):
    - **Unit:** each row of the table in [A hop](#a-hop). The reasons to refuse a map. Typed answers.
    - **Socket:** no hop, line, or hint is sent early. A restart in the trace. The time ends during a hop.
    - **End to end,** with the fake agent: all steps in two repos, the dial on Ship, and no map.
    - **UI:** the click, the card, the keys, the narrow window, and **Start it**.
    - **Real agents:** if the paths are good. It needs the owner's OK. The loop ran to its end on Claude Code on 2027-01-01.

## Plan

1. **`map_set` and the map** in the run's file, with its checks. Done.
2. **The stage `trace`** and `task.trace`, with the events and the time. Done.
3. **The Explore loop** becomes a learning session, with the new order and the line about your guess. Done.
4. **The app:** the **Map** tab, the hops, the end, and **Start it**. Done.
5. **The docs:** the Explore loop, TDDs 0019, 0021, 0022, and 0028, ADR 0024, and the glossary. Done.
6. **Side-by-side check** of screens 16 and 272, in light and dark, with `make previews`. Done.

## Open

Nothing.

What @andresousadotpt decided on 2027-01-01:

- **Each Explore loop is a learning session,** except with the learning dial on Ship.
- **The plan moves to the end** of the Explore loop, after the close.
- **Screen [272](../../design/previews/practice-and-learning/272-trace.png)** shows the trace. The map has no box for the next hop, as screen 16 has.

## Sources

- [Ko et al., 2006](https://faculty.washington.edu/ajko/papers/Ko2006SeekRelateCollect.pdf): developers spend about 35% of a maintenance task moving through code, and often follow cues that mislead. So you do the looking, and a hint is one click away.
- [Reading unfamiliar code](../learning/science.md#reading-unfamiliar-code): experts guess what the code does, then look for signs that they're right.
- [Tines](https://mobbin.com/screens/e882f869-3ec2-4cfd-94e8-49436acf3e2a), read on 2027-01-01: the thread on the left, a small map of linked boxes on the right.
