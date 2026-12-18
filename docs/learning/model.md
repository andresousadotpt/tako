# Learner model

tako's memory of you. Agents already remember **the code** (`AGENTS.md` and similar files). No tool remembers **you**. The learner model does.

## What it stores

Per area (a concept or a code area):

- when you last proved you know it
- how often your predictions are right
- how well your confidence matches your results (calibration)
- your level, from "the agent shows you" to "you do it alone" (see [cognitive apprenticeship](science.md#cognitive-apprenticeship))

Everything else reads from it: the skill dial, practice items, and the [dose grid](../loops/README.md#how-much-learning-the-dose-grid).

It's plain local files (Markdown or JSON) in `~/.tako`. You own them and can read them.

## Confidence

You set your confidence when you predict:

- **Before** you see the result, not after.
- 3 buttons: "guessing", "fairly sure", "certain". Faster than a slider, and a 0–100 scale is fake precision.
- Over time, tako compares your confidence with your results. That shows how much you really know, not only what you say.

## The skill dial

Per area, not global. It moves on its own based on your results.

- In areas you know well, the agent does the whole task.
- In areas you're learning, the agent leaves a small gap for you (one function, one test). The gap grows as you improve.

## Things you already know

They don't get practice items now, but they aren't forgotten. They stay in the model with a "last proven" date. Knowledge fades, so tako adds a light check after months. The time between checks grows each time you pass.

## Business knowledge

Business rules and decisions are often not in the code at all.

- You can pin them: "keep this".
- When you explain a business rule in a prompt, tako offers to keep it.

They go to the repo's knowledge file in `~/.tako`. You practice from it, and agents read it as context.

## Ledgers

- **Black box ledger**: code you shipped but never reviewed, predicted, or wrote. A "bus factor of you" for each module. Keep it small, not empty.
- **Learning debt**: reviews you skipped (urgent loop, skipped questions). tako offers to clear them in calm time.
- **Delegation ratio**: per area, how much you predicted or wrote versus only approved. Shown, not enforced. There is no limit on prompts.

## Reports

- **2-minute retro** at the end of a session: "What surprised you?" One line. If it was a wrong prediction, it becomes a practice item.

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

- **Color** shows how well you know each area. Dark areas are black boxes.
- **Click a node** to see its [notes](notes.md), practice items, last proven date, and learning debt.
- **Filter** by repo, by level, or to show only what changed this week.

### Hundreds of repos

- By default, the graph shows the repos you worked on this month. Repos you haven't touched in a while fade out.
- The repo picker lists recent repos first, and you can search it.
- Search finds any repo, folder, or concept.
- The header line follows where you are: "all repos · you know 40%" in the graph, the repo name in the repo map.

### Open

- **UI, for the designer.** How zoom, fading, and the switch between the two views look.
