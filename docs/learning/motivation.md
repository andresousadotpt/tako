# Motivation

Learning shouldn't feel like school. It should be fun.

## Careful with rewards

External rewards can take away the joy of doing something for its own sake. This is the overjustification effect (Deci, Koestner & Ryan, 1999). Coins for shipping would reward skipping the learning.

So tako rewards **learning behavior**, not volume:

- predictions that get better
- confidence that matches results
- learning debt you cleared

## Your tako is your knowledge

- The tako pet is a picture of what you know, not a coin counter. It grows a tentacle for each concept you master, which is level 5. The tentacle gets paler when it's time to check if you still know it, and only a wrong answer takes it away. @andresousadotpt decided this on 2026-12-29.
- **Fog of war**: a new repo's map starts dark. It lights up as you explore and prove what you know.
- **No streaks.** tako never counts days in a row, so a break costs you nothing. Items wait for you, and the [Practice page](practice.md#the-practice-page) shows only a few a day when you're back.

## Sharing

> **Soon.** Sharing needs a server. It comes with self-hosting.

Share with a team or publicly. Show your pet, the concepts you mastered, and your scores. Teams can see who knows which part of the codebase.

## Why this works

It fits self-determination theory, which says people stay motivated when they have:

- **Autonomy**: you choose your loops and arms.
- **Competence**: you see real progress.
- **Relatedness**: you share with others.

## Show progress with real numbers

Learning feels slower step by step, even when it works better. People also misjudge their own speed (see the [METR study](science.md#evidence-how-you-use-ai-decides-whether-you-learn)). So tako shows both sides, measured:

- **Delivery**: what shipped, and how long it took.
- **Learning**: better predictions, better calibration, a smaller black box, cleared learning debt.
- **Cost**: the time learning took. See [Friction](model.md#friction).

> "You shipped 3 features this week, and your predictions in `auth` went from 40% to 75% right."

### The Progress page

Click **You** at the bottom of the sidebar. [The page](../../design/previews/progress/263-progress-states.png) counts this month, over all your repos.

| Number                | What it counts                                                                          |
| --------------------- | --------------------------------------------------------------------------------------- |
| **Shipped**           | PRs that tako opened and that got merged                                                |
| **Predictions right** | How many of your guesses were right, next to last month. It shows after 5 guesses       |
| **Concepts proven**   | Concepts you've shown you know, and how many are new this month                         |
| **Practice**          | Practice items you answered, and if you did most of them while arms worked              |
| **Learning took**     | The time that learning added to your tasks. Practice counts apart, as it delays no task |

Under the numbers is your pet, and your [ledger](model.md#ledgers): black boxes and skipped questions, the oldest first.

### Clear one from your ledger

**Start** opens the code of the oldest item: the change in its session, or the file as it is now. With no session for that repo, tako starts a new one there.

- **A black box** is done once you've read the file.
- **A skipped question** asks what the code does, and why. Write one or two sentences. An agent checks them: right on the first or the second try clears it.
- **When no agent can check it,** nothing counts, and it stays.

A row you cleared stays on the page with a check until you leave.
