# Learner model

tako's memory of you. Agents already remember **the code** (`AGENTS.md` and similar files). No tool remembers **you**. The learner model does.

## What it stores

Per area (a concept or a code area):

- when you last proved you know it
- how often your predictions are right
- your results in each of the [three abilities](#three-abilities)
- how well your confidence matches your results (calibration)
- your level, from "the agent shows you" to "you do it alone" (see [cognitive apprenticeship](science.md#cognitive-apprenticeship))

Everything else reads from it: the skill dial, practice items, and the [dose grid](../loops/README.md#how-much-learning-the-dose-grid).

It's plain local files (Markdown or JSON) in `~/.tako`. You own them and can read them.

## Three abilities

You can know how `auth` works and still not find a bug in it. So tako keeps your results in each area for three abilities: **understanding** the ideas, **reading** code, and **debugging**. @andresousadotpt decided this on 2026-12-27.

- When tako makes a new practice item or suggests a learning session, it favors your weakest ability in that area. It doesn't change when items come back.
- An area still has one level and one skill dial.

## Confidence

You set your confidence when you predict:

- **Before** you see the result, not after.
- 3 buttons: "guessing", "fairly sure", "certain". Faster than a slider, and a 0–100 scale is fake precision.
- Over time, tako compares your confidence with your results. That shows how much you really know, not only what you say.

## The skill dial

Per area, not global. It sets how much of the code the Writer leaves for you, and it moves on its own based on your results.

- The Writer leaves code for you only with the learning dial on Learn, or in a learning session. On Balanced, a blank would hold up your delivery. @andresousadotpt decided this on 2026-12-28.
- In areas you know well, the Writer does the whole task.
- In areas you're learning, the Writer leaves a **blank**: code for you to write, marked in the diff. It starts small, like one function or one test, and grows as you improve.
- A blank needs a decision from you, like what to do when a call fails. Code you can type without thinking isn't a blank.
- You write the blank in the editor, or hand it back to the Writer. Handing it back is a skip: it goes to learning debt, except in a learning session.
- In a blank, the editor's completion opens only with ⌃Space, so you try to recall the name first. See [TDD 0015](../tdds/0015-code-intelligence.md#completion).
- The loop waits for the blank, and so does **Open PR**. When you're done, the loop goes on, and the Coach checks what you decided.
- If you hand back more than half of your last 10 blanks, the next one is [one line](../../design/previews/ship-a-feature/271-smaller-part.png), and the Writer writes the rest of the function. Write three in a row, and you get a whole function again.
- A blank you fill moves the dial up. One you hand back or get wrong moves it down.

## Things you already know

They don't get practice items now, but they aren't forgotten. They stay in the model with a "last proven" date. Knowledge fades, so tako adds a light check after months. The time between checks grows each time you pass.

## Business knowledge

Business rules and decisions are often not in the code at all.

- **You pin one:** select a line in the thread, right-click, then **Keep this**.
- **tako offers:** when your prompt has a business rule, tako asks **Keep this rule?** under it. At most once per task.

You can change the words first, and pick the repo. A line with a secret isn't kept. See [screen 240](../../design/previews/ship-a-feature/240-keep-a-rule.png).

They go to the repo's knowledge file in `~/.tako`. You practice from it, and agents read it as context.

## Ledgers

- **Black box ledger**: code you shipped but never reviewed, predicted, or wrote. A "bus factor of you" for each module. Keep it small, not empty.
- **Learning debt**: reviews you skipped (urgent loop, skipped questions). tako offers to clear them in calm time. A skip never lowers your level. It clears when you explain its code back, and it's right on the first or on the second try. Reading the code clears only a black box. A skip in a [learning session](../loops/learning.md) makes no debt, because nothing ships from it. @andresousadotpt decided this on 2026-12-29.
- **Delegation ratio**: per area, how much you predicted or wrote versus only approved. Shown, not enforced. There is no limit on prompts.

## Friction

tako measures what learning costs you, like a performance bug ([Risks](../planning/risks.md#friction)). Per question type (a prediction, a flash round item, explain back, a blank), it stores:

- the time you took to answer,
- how often you skipped it.

What it does with them:

- **Shows the cost.** At the end of a task: "Learning took 40 seconds of this 12-minute task."
- **Makes it easier first.** If you skip a type more than half the time, tako tries a faster one, like a pick from a list in place of a typed answer.
- **Then cuts what doesn't help.** If you skip that too, and your predictions in those areas don't get better, tako asks less. The explain back never gets rarer, only easier.

The easier question comes first because a skip can mean two things: the question doesn't help, or you're starting to hand everything over. @andresousadotpt decided this on 2026-12-27.

## Brain map

A map of what you know. Open it any time, like the graph view in Obsidian. It's not a weekly report.

It reads from the learner model, so it's always up to date.

### Two kinds of knowledge

- **Concepts**: OAuth, Rust async, a business rule. They're global and span repos.
- **Code areas**: `src/auth/`, `lib/net.ts`. Each belongs to one repo.

### Two views

| View         | What it shows                                                                                                                                                           |
| ------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Graph**    | The default. All your repos at once. Round nodes are concepts, square nodes are code, and repos form clusters. "OAuth" links to 12 repos, and you see you know it in 3. |
| **Repo map** | One repo at a time, as a treemap sized by lines of code. Pick the repo at the top. Code arms wrote that you never read shows as pale dashed boxes.                      |

A **bridge** in the graph links a concept you know in one repo to the same concept in code you never read. It points to what you can learn fast. The Scribe tags code with concepts, so bridges work without search by meaning. Search by meaning finds more of them.

In both views:

- **Color** shows how well you know each area: the darker the blue, the better. A pale dashed box is code you never read.
- **Click an area** to see how well you know it and when you last proved it. A concept's card also shows where it shows up in your code, and how many practice items it has.
- **Not in your head yet?** **Take a 5-minute tour** of a code area, or let tako **quiz you**. Both open a new session with the prompt in the composer, and you send it.
- **I already know this** says that you knew an area before tako. You can undo it. tako asks you one question there later, to check.

In the graph:

- **Filter** by repo, by when you worked on it, or by what you want to see: everything, what changed this week, areas you know, or only areas with your own [notes](notes.md).
- **Click a concept with a bridge,** then **Show me.** A new session opens with a prompt that asks what's the same in the code you never read, and what's different. You send it.
- **Drag** to move, and **zoom** with a pinch or the buttons. Esc goes one step back.
- **Replay this week** shows the last 7 days, one step per change, and what moved it: "Retries went up to 'You know it', after a right guess."

In the repo map, click a folder to pick it, and click it again to open it. The list below has the same files and folders, and you can filter and sort it.

### Hundreds of repos

- By default, the graph shows the repos you worked on this month. Repos you haven't touched in a while fade out.
- The repo picker lists recent repos first, and you can search it.
- Search finds any repo, folder, or concept.
- The header line follows where you are: "all repos · you know 40%" in the graph, the repo name in the repo map.
