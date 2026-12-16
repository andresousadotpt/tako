# Loops

A loop is how tako moves from doing to learning. There is one base loop, and a variant for each kind of task.

## The base loop

```
Intent → Predict → Delegate → Compare → Keep
```

1. **Intent**: tako classifies the prompt: feature, debug, research, learning, explore a new codebase, refactor, or urgent.
2. **Predict**: you make a small, fast guess and say how confident you are. Arms already work in the background; only their result is hidden. The time adapts to you:
    - It starts at 30 seconds.
    - While you type or dictate, the timer extends. Dictation is fast, so 30 seconds is usually enough. Typing gets more.
    - No typing and no dictation: it stays at 30 seconds.
    - No answer when time runs out counts as **a gap**: "I don't know this." It's a signal, not a failure. The area gets more learning.
    - A "Don't know" button does the same without waiting.
3. **Delegate**: arms do the work. You practice while you wait.
4. **Compare**: tako shows your guess next to the result. This is where learning happens.
5. **Keep**: tako decides what to save, and how. See [Practice](../learning/practice.md) and [Learner model](../learning/model.md).

## How much learning: the dose grid

|                 | **Area you know**                | **New area**                                 |
| --------------- | -------------------------------- | -------------------------------------------- |
| **Low stakes**  | Just ship. No prediction.        | Light prediction, one practice item at most. |
| **High stakes** | Explain it back before approval. | Full loop: try first, gaps, explain back.    |

- "Know" comes from the [learner model](../learning/model.md).
- Stakes come from the change. Auth, payments, migrations, concurrency, and deleting data are high stakes.

## The loops

| Loop                    | When                                             |
| ----------------------- | ------------------------------------------------ |
| [Feature](feature.md)   | Building something new                           |
| [Debug](debug.md)       | Finding and fixing a bug. The most valuable one. |
| [Research](research.md) | A question or topic you want to understand       |
| [Learning](learning.md) | A session only for learning                      |
| [Explore](explore.md)   | A codebase you've never been in                  |
| [Refactor](refactor.md) | You write, the agent reviews                     |
| [Urgent](urgent.md)     | Just ship it, learn later                        |
| [Delayed](delayed.md)   | Practice that comes back days and weeks later    |

## Pick a loop

A loop decides which [arms](../product/arms.md) run: each stage names its arms. So you pick a loop, not arms one by one.

The first one set wins:

1. **Task**: you name a loop in the prompt or the palette (`/debug`).
2. **Session**: the default you picked when you started the session.
3. **Repo**: the repo's default, for example "payments always uses the careful loop".
4. **You**: your default. Out of the box it's **Auto**: tako picks a loop from the prompt's intent.

Before arms start, tako shows the loop and its arms. You can change them, then go. In Auto, a small task gets only the arms it needs, like the Reader and the Writer.

## Custom loops

- A loop is a named list of stages (Predict, Delegate, Compare, Keep, …) plus rules: when it starts, and how much learning it adds.
- Loops are YAML files. tako runs the loop from the YAML. A visual canvas (like n8n) edits the same file.
- When you create a loop, tako asks: global (`~/.tako/loops/`) or repo (`.tako/loops/`)?
- Share loops with a team or publicly.
