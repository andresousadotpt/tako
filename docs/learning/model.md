# Learner model

tako's memory. Agents already remember **the code** (`AGENTS.md`, `CLAUDE.md`). Nobody remembers **the human**. The learner model does.

## What it stores

Per area (a module, a concept, a language feature):

- when you last proved you know it
- how often your predictions are right
- how well your confidence matches your results (calibration)
- your stage, from "the agent shows you" to "you do it alone" (see [cognitive apprenticeship](science.md#cognitive-apprenticeship))

Everything else reads from it: the skill dial, practice items, and how much learning a task gets.

It's plain local files (Markdown or JSON) in `~/.tako`. You own them and can read them.

## Confidence

You set your confidence when you predict:

- **Before** you see the result, not after.
- 3 buttons: "guessing", "fairly sure", "certain". Faster than a slider, and a 0–100 scale is fake precision.
- Over time, tako compares your confidence with your results. That shows how much you really know, not only what you say.

## The skill dial

Per area, not global. It moves on its own based on your results.

- In areas you know well, the agent just ships.
- In areas you're learning, the agent leaves a small gap for you (one function, one test). The gap grows as you improve.

## Things you already know

They don't get practice items now, but they aren't forgotten. They stay in the model with a "last proven" date. Knowledge fades, so tako adds a light check after months. The time between checks grows each time you pass.

## Business knowledge

Business rules and decisions are often not in the code at all.

- You can pin them: "keep this".
- When you explain a business rule in a prompt, tako offers to keep it.

They go to a project knowledge file. You practice from it, and agents read it as context.

## Ledgers

- **Black box ledger**: code you shipped but never reviewed, predicted, or wrote. A "bus factor of you" for each module. Keep it small, not empty.
- **Learning debt**: reviews you skipped (urgent loop, skipped questions). tako offers to clear them in calm time.
- **Delegation ratio**: per area, how much you predicted or wrote versus only approved. Shown, not enforced. There is no limit on prompts.

## Reports

- **2-minute retro** at the end of a session: "What surprised you today?" One line. If it was a wrong prediction, it becomes a practice item.

## Brain map

A map of what you know. Open it any time, like the graph view in Obsidian. It's not a weekly report.

- **Nodes** are areas: modules, concepts, business rules.
- **Links** show how areas connect: imports, calls, shared concepts.
- **Color** shows how well you know each area. Dark areas are black boxes.
- **Click a node** to see its notes, practice items, last proven date, and learning debt.
- **Filter** by project, by stage, or to show only what changed this week.

It reads from the learner model, so it's always up to date.
