# Loops

A loop is how tako moves from doing to learning. There is one base loop, and a variant for each kind of task.

## The base loop

```
Intent → Predict → Delegate → Compare → Keep
```

1. **Intent**: tako works out what kind of task the prompt is: feature, debug, research, learning, explore, refactor, or urgent. See [Read the prompt](#read-the-prompt).
2. **Predict**: you make a small, fast guess and say how confident you are. Arms already work in the background; only their result is hidden. The time adapts to you:
    - It starts at 30 seconds.
    - While you type or dictate, the timer extends. Dictation is fast, so 30 seconds is usually enough. Typing gets more.
    - No typing and no dictation: it stays at 30 seconds.
    - The timer waits while tako isn't in front, or while you're in another session.
    - No answer when time runs out counts as **a gap**: "I don't know this." It's a signal, not a failure. The area gets more learning.
    - A "Don't know" button does the same without waiting.
3. **Delegate**: arms do the work. You practice while you wait.
4. **Compare**: tako shows your guess next to the result. This is where learning happens.
5. **Keep**: tako decides what to save, and how. See [Practice](../learning/practice.md) and [Learner model](../learning/model.md).

## How much learning: the dose grid

|                 | **Area you know**              | **New area**                                 |
| --------------- | ------------------------------ | -------------------------------------------- |
| **Low stakes**  | Just ship. No prediction.      | Light prediction, one practice item at most. |
| **High stakes** | Explain it back before the PR. | Full loop: predict, explain back.            |

- "Know" comes from the [learner model](../learning/model.md).
- Stakes come from the change. Auth, payments, migrations, concurrency, and deleting data are high stakes.
- tako finds both with rules. See [Read the prompt](#read-the-prompt).
- **Try first** is only for the learning dial on Learn, or a learning session. There, the Writer may leave you a [blank](../learning/model.md#the-skill-dial). @andresousadotpt decided this on 2026-12-28.
- **Explain it back** comes when you press **Open PR**. It never blocks you: **Skip** is always there. What you skip goes to [learning debt](../learning/model.md#ledgers).

## Read the prompt

tako reads each prompt with fixed rules, in `takod`. It doesn't ask a model, so it costs no tokens and no wait. Before arms start, the plan shows what tako found. You change it, then go.

| What                         | How tako finds it                                                                                                                                                                          |
| ---------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| **Intent**                   | Words in the prompt, like "error" or a stack trace for debug, "why" for research, "teach me" or "learn" for learning, "rename" for refactor, "hotfix" for urgent. Nothing matches: feature |
| **Area**                     | The paths the prompt names, or the file open in the editor. With none, the repo. With no repo, the topic in the prompt                                                                     |
| **You know it, or it's new** | The area's level in the [learner model](../learning/model.md). No data yet: new                                                                                                            |
| **Stakes**                   | High when the prompt or the area matches the stakes list: auth, payments, migrations, concurrency, deleting data. A repo can add [its own paths](#high-stakes-paths)                       |
| **How many arms** (in Auto)  | See [Arms in Auto](#arms-in-auto)                                                                                                                                                          |

- **Each chip is a menu** until you press **Go**, like [screen 234](../../design/previews/build-your-own/234-change-what-tako-found.png). In Auto, another intent picks another loop.
- **Stakes only go up** once arms work. When an arm's diff touches a path on the stakes list, the task turns high stakes, and a card says which file did it. Explain back then comes before the PR.
- **Your change wins.** A loop you name (`/debug`) skips the intent rules. A change in the plan holds for the rest of the task.
- **Why rules:** they're instant and give the same answer every time. Asking the agent would cost tokens and make you wait before arms start.
- tako counts how often you change what it found. If you change it often, the rules need work.

### Arms in Auto

In Auto, the Writer always starts. The other arms of the loop start only for a reason:

| Arm                 | Starts when                                                                           |
| ------------------- | ------------------------------------------------------------------------------------- |
| Reader              | The area is new, or the session has two or more repos                                 |
| Splitter            | Two or more repos. Or a new area or high stakes, when the prompt names more than docs |
| Tester and Reviewer | Always, except when the prompt names nothing but docs, like "Fix a typo in README.md" |
| Skeptic             | High stakes                                                                           |
| Researcher          | The research or the learning intent                                                   |

- **The others say "not needed"** in the plan. **Add** starts one for this task only, and **Remove** leaves one out.
- **Your own arms always start.** So does an arm with a job of its own in a stage, like the Splitter that lists ideas in the debug loop.
- **When you pick the loop,** all of its arms start.

### High-stakes paths

A repo can add files and folders to the stakes list, in its own `settings.yaml`:

```yaml
high_stakes:
    - src/ledger
    - infra/prod.tf
```

## The retro

Once per session, after the first compare you close, tako asks one line: "What surprised you?"

- Type or dictate it. **Esc** skips it, with no penalty.
- tako saves the line as a [note](../learning/notes.md).
- If it names a surprise that has no practice item yet, the Scribe makes one.
- A [learning session](learning.md) asks "What's still unclear?" instead.
- Turn it off in [Settings](../product/settings.md#loops-and-learning).

## The loops

| Loop                               | When                                             |
| ---------------------------------- | ------------------------------------------------ |
| [Feature](feature.md)              | Building something new                           |
| [Debug](debug.md)                  | Finding and fixing a bug. The most valuable one. |
| [Socratic](debug.md#socratic-mode) | A bug you want to find yourself                  |
| [Refactor](refactor.md)            | An area you almost master                        |
| [Urgent](urgent.md)                | You must ship now and learn later                |
| [Explore](explore.md)              | A codebase you've never been in                  |
| [Research](research.md)            | A question or topic you want to understand       |
| [Learning](learning.md)            | A session only for learning                      |

## Pick a loop

A loop decides which [arms](../product/arms.md) run: each stage names its arms. So you pick a loop, not arms one by one.

tako uses the first of these that is set:

1. **Task**: you name a loop at the start of the prompt, like `/debug`. `/auto` goes back to Auto for one task.
2. **Session**: the default you picked when you started the session.
3. **Repo**: the repo's default, for example "payments always uses our custom `careful` loop".
4. **You**: your default, on the [Arms and loops page](../../design/previews/build-your-own/227-arms-and-loops-states.png). Until you change it, it's **Auto**: tako picks a loop from the prompt's [intent](#read-the-prompt).

Before an arm writes, tako shows the loop and its arms. You can change them, then press **Go**. The arms that only read start at once. The [urgent loop](urgent.md) doesn't wait for **Go**. In Auto, a small task gets only the arms it needs, like the Reader and the Writer.

In the command palette, [type `/`](../../design/previews/build-your-own/230-palette-loops.png) to see your loops. ⌘↵ starts your text in the urgent loop. `/learning` needs no task: it [asks what you want to learn](learning.md).

**Change** next to the loop's name picks another one, until you press **Go**. The new loop starts from its first stage, and the old steps go.

A loop with a mistake in its file doesn't start. tako says which line to fix, and your prompt stays in the composer. Fix the file, or pick another loop.

## While a loop runs

A strip shows the loop's stages: what's done, who works now, and what comes next. [Here's how it looks](../../design/previews/build-your-own/226-loop-running.png). In a long thread, the strip [stays at the top](../../design/previews/build-your-own/229-loop-strip-in-view.png) while you scroll.

| What happens                     | What you do                                                                                                                                 |
| -------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------- |
| A gate waits for you             | Do your part, then press **Continue**. You can [write to the next arms](../../design/previews/build-your-own/231-gate-your-words.png) first |
| The Writer left a part for you   | **Write it** or **Hand it back**, on the card in the diff ([a blank](../learning/model.md#the-skill-dial))                                  |
| The Reviewer sends the work back | Nothing. You see what's wrong, and which round it is                                                                                        |
| It said no too often             | **Go on** without a fix, or tell the Writer what to change                                                                                  |
| An arm failed                    | **Start again**. The loop goes on when the arm is done                                                                                      |
| You stopped an arm               | **Go on without it**, or send it a prompt                                                                                                   |
| tako stopped by accident         | **Go on**. The arms that weren't done run again                                                                                             |

You can talk to an arm at any time. The loop waits until the arm has answered.

## Custom loops

- A loop is a named list of stages, plus rules: when it starts, and how much learning it adds.
- A stage names its arms, which run at the same time. Predict, Compare, and Keep are stages that tako runs itself. In a [learning session](learning.md), so are Pretest, Explain, Due, and Close.
- A stage can say what its arms do there. So the Splitter plans steps to build in one loop, and ideas to test in another.
- Predict can ask a question of its own, like "What do you think the cause is?" You answer in your own words.
- A gate between two stages waits for you: for **Go** on the plan, or for **Continue**.
- A stage can send the work back, like the Reviewer to the Writer, a set number of times. Then the loop stops and asks you.
- Loops are YAML files. [ADR 0024](../adrs/0024-arm-and-loop-files.md#loop-file) lists every field. tako runs the loop from the YAML. You can also change them on the [loop canvas](#the-loop-canvas).
- A loop can set a model for all its arms, or for one stage, never for one arm. An arm's own setting wins over the loop's. See [ADR 0016](../adrs/0016-model-settings.md).
- When you create a loop, tako asks: global (`~/.tako/loops/`) or repo (`.tako/loops/`)?
- Share loops with a team or publicly.

### The loop canvas

The **loop canvas** is a visual editor for a loop, like n8n. In **Arms and loops**, open **Loops** and press **Edit** on a loop. [Here's how it looks](../../design/previews/build-your-own/14-loop-canvas.png).

| To                         | Do this                                                                                     |
| -------------------------- | ------------------------------------------------------------------------------------------- |
| Add an arm                 | Drag it onto a stage                                                                        |
| Add a stage                | Press **+ Stage**, name it, then drag an arm onto it                                        |
| Add a stop for you         | Press **+ Gate: you check**. Click the gate to write what you do there                      |
| Move an arm                | Drag it onto another stage, or click it and pick the stage. **Undo** or ⌘Z takes it back    |
| Change a stage             | Click it: its model, how often it runs, where the work goes when it fails, and what arms do |
| Move or remove a part      | Click it, then **Move** or **Remove**                                                       |
| See which model an arm has | Click the arm. The panel also says why                                                      |

- **Each change is saved at once.** The file is next to the canvas. You can type in it too, and the canvas follows.
- **A loop that tako ships** can't change. Press **Copy** and change your copy.
- **A mistake in the file** has a red line. The canvas keeps the last good version, and **Ask an agent** helps you fix it.
- **You changed the file somewhere else?** That version wins. **Do it again** repeats your last change on top of it.
