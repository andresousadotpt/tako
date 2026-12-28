# Explore loop

For a codebase you've never been in. The goal is **not** to understand all of it. It's to understand **enough for your goal**, then widen step by step. The agent builds a plan, but the plan is a learning path for your goal, not a tour of every folder.

1. **Goal**: why are you here? Fix a bug, build a feature, own a module, review a pull request. The goal sets the scope.
2. **First guess**: look at the folder tree and README. "Where does a request come in?" You answer in your own words while the Reader works.
3. **Map**: the Reader makes a one-page map: entry points, main modules, data flow, external services, tests. Compare it with your guess. Domain terms go to a glossary.
4. **Plan**: small steps of 15–30 minutes, only what your goal needs. Each step ends with a small check. You can reorder or skip steps.
5. **Trace one real path** from start to end (one request, command, or job). At each step, you guess where it goes next before the agent shows it.
6. **Learning tests**: write a small test for what you think the code does, and run it. If the code disagrees with you, keep that as a practice item.
7. **Learn the "why"**: for surprising code, the agent finds the reason in git history, pull requests, issues, and ADRs, with sources. It also shows who knows this area best, so you know who to ask.
8. **First small change**: the Reader picks a low-risk task near your goal. It runs through the feature loop with full learning.
9. **Widen**: as your goal grows, the plan adds the next ring of code.

On the [brain map](../learning/model.md#brain-map), the repo starts as **fog of war**. Areas light up as you trace, predict, and change them.

Why this order: see [Learning science › Reading unfamiliar code](../learning/science.md#reading-unfamiliar-code).

← [All loops](README.md)
