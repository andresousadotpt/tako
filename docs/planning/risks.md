# Risks

What can go wrong, and how tako deals with it.

## Friction

Every second of learning feels like a tax. There's no single fix, but there are rules:

- **The agent never waits for you.** Arms start as soon as you send the prompt. You predict while they work; only the result is hidden. Predicting adds no delay.
- **During delivery, learning happens in wait time.** In feature, debug, refactor, and urgent work, learning ends when the arms finish. The only exception is the explain-back for high-stakes changes.
- **Learning sessions are separate.** When you want to take your time, use a [learning session](../loops/learning.md).
    - **Use the time your estimate leaves free.** A story estimated at 1 point is about 1 day. With arms, you deliver in the morning. The rest of the day can go to learning what you shipped.
    - **Count review time.** Other people reviewing your work, and you fixing their comments, uses that time too. tako subtracts it first. A review comment that surprised you is also a wrong prediction, so it's good material for the session.
- **Flash rounds** are short and review-only. See [Practice](../learning/practice.md#flash-rounds).
- **Cheapest input first.** Tap, then pick from a list, then dictate, then type. Typing is only for the one-line explain-back.
- **A budget per task.** One prediction and one compare per task by default. Fewer in areas you know.
- **Measure friction like a performance bug.** Track the time and skip rate of each question type. Types that people skip and that don't improve predictions get shown less, or removed.
- **Show the cost.** "Learning took 40 seconds of this 12-minute task."

## People skip everything

tako must be worth using as a workspace, even with learning turned down. If it's only a learning tool, people leave when they're busy.

- **Useful first.** Parallel arms, git, the editor, schedules, and bots work without the learning layer.
- **A dial, not a switch.** Per project or area:
    - _Learn_: the full loop.
    - _Balanced_ (default): the [dose grid](../loops/README.md#how-much-learning-the-dose-grid) decides.
    - _Ship_: no gates. Skipped learning goes to learning debt.
- **Skipping is allowed.** A skip isn't punished. It counts as a gap and goes to learning debt.
- **Never nag.** At most one learning-debt reminder per session. The rest waits in the [brain map](../learning/model.md#brain-map).

## Wrong practice items

A wrong item teaches a wrong fact. Every item needs a source. See [Practice › Sources](../learning/practice.md#sources).

## Learning trivia

"Which file has X" isn't worth remembering, and it goes stale. Prefer reasons and concepts.

## Feeling slower

Learning feels slower step by step, even when it works better. But parallel arms still deliver big features much faster than working alone. tako shows both delivery and learning with real numbers. See [Motivation](../learning/motivation.md#show-progress-with-real-numbers).
