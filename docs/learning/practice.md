# Practice

The goal is **understanding, not memorizing**. Flashcards are one format of many.

## When an item is made

Only for things that aren't obvious **to you**. "Not obvious" is the gap between what you predicted and what happened, not a property of the code. tako makes an item when:

- your prediction was wrong (always when you were confident and wrong),
- the concept is new to you,
- you skipped the question about a high-stakes change, or left a gap in your answer, or
- an arm hit [an error that teaches something](#errors-that-arms-fix).

Your confidence decides what happens:

|               | Right                                               | Wrong                                |
| ------------- | --------------------------------------------------- | ------------------------------------ |
| **Confident** | You know it. No item now, a light check much later. | The most valuable item. Always kept. |
| **Unsure**    | Shaky. A light item, back soon.                     | New area. Teach first, item later.   |

This filters out boilerplate on its own. It's also personal: what's obvious to you may not be to someone else.

## Errors that arms fix

Arms hit errors and fix them, and you never see it. But solving errors is one way people learn ([Learning science](science.md#how-people-used-the-ai)). So tako keeps the useful ones: "The Writer hit this error. What caused it?" @andresousadotpt decided this on 2026-12-27.

- **Only errors that teach a concept,** like a call that was never awaited. Not a typo or a missing import.
- **Only in an area that's new to you,** or that you're still learning.
- **Only when the fix worked:** the command that failed passes after the arm changed a file. It doesn't matter how the arm changed it. A command that was interrupted proves nothing.
- **At most one per task.**
- The item shows the error and hides the fix. tako removes secrets from the error first.

## Formats

The format depends on the kind of knowledge:

| Kind of knowledge                                       | Format                                                                 |
| ------------------------------------------------------- | ---------------------------------------------------------------------- |
| A fact ("where are tokens stored?")                     | Flashcard                                                              |
| A reason ("why reuse sessions instead of a new table?") | Explain it back in one sentence. The agent checks it.                  |
| Behavior ("what does this return for X?")               | Predict the output, trace the code                                     |
| Structure ("how does this change fit together?")        | Parsons problem: put the diff's lines in order                         |
| Judgment ("which fix is safer?")                        | Multiple choice, then "why?"                                           |
| A skill ("write the retry logic")                       | Coding exercise: fill a blank, fix a planted bug, extend a function    |
| A side effect ("what breaks if we remove this line?")   | "Break it": predict, then run the tests                                |
| The cause of an error ("why did this fail?")            | Multiple choice, then "why?"                                           |
| Your own code                                           | No-AI drill: rebuild a small function without help. Rare and optional. |

Prefer items about reasons and concepts ("why does it reuse sessions?") over locations ("which file has X?"). Locations aren't worth remembering, and they go stale.

## Items tied to code

Codebase knowledge goes wrong when the code changes. Concepts stay true. So each codebase item stores the code it's about. When that code changes, the item turns into a new question: "This changed. What do you think changed, and why?"

## Scheduling

Learning doesn't end with the task. Items come back over days and weeks, and this is where long-term memory forms. tako schedules them with [FSRS](https://github.com/open-spaced-repetition) (what Anki uses now), not the old SM-2.

- **The first day:** in 2 days when you just saw the answer, like a surprise at Compare. On the same day when you didn't, like an error that an arm fixed.
- **After your first answer:** tomorrow when you got it wrong, in about 5 days when you got it right, and in 14 days when it was easy.
- **Then the waits grow** each time you get it right.

## Flash rounds

While arms work: 3 quick items in about 60 seconds. [Screen 261](../../design/previews/practice-and-learning/261-flash-rounds.png) shows a round.

- **tako offers, and you start.** After 10 quiet seconds, one line comes on top of the message box: "3 quick items while 3 arms work", with **Start** and **Not now**. It never takes the focus. Tab from the empty message box reaches it.
- **At most one offer an hour.** When you skip a lot, it's one every 3 hours. No offer comes while you type, while a question waits for you, or in a repo you only want to ship in.
- **One tap each.** **1** to **4** or a click picks an answer. A flashcard needs Space first, then you rate it.
- **A right answer goes on by itself** after a second. Space or the mouse on the card holds it. With VoiceOver, the next item always waits for you.
- **The open item stays when the arms finish.** "The arms are done. This is the last one." No new item comes.
- **A question for you comes first.** When an arm asks you something, the item hides, and it comes back after you answer.
- **Esc stops the round.** Nothing you skip counts against you.
- **Review only.** Only items you've seen before. New or hard items go to a [learning session](../loops/learning.md).
- **Aim for about 85% right.** Too easy teaches nothing. Too hard makes people quit. (Wilson et al., 2019, found that about 15% errors works best. They tested models and simple tasks, so 85% is a starting point to tune.)
- **Difficulty adapts.** Two misses in a row: the next item is easier. Many right in a row: harder. "Too hard" moves the item to a learning session, with no penalty.
- **A wrong answer is a short reveal.** The right answer in one line, with its source, and the item comes back sooner. It waits until you press **Next** or Space. The explanation waits for a learning session.

## The Practice page

**Practice** in the sidebar opens a page with every item that's ready now. The sidebar shows how many: "3 ready".

- **Ready** means its [day](#scheduling) has come.
- **At most 20 a day.** After a break, the rest wait. tako shows the ones you're most likely to forget first.
- **One card per item,** in its [format](#formats). The card's footer shows the repo, the source, **Read this**, and **Flag**.
- **Answer in any order.** A flashcard flips with Space, and you rate it: **Forgot**, **Recalled with effort**, or **Recalled easily**. For other formats, tako checks your answer, and runs the tests when it can. When nothing can check it, you compare it yourself and rate it the same way.
- **Use the keyboard.** Tab goes to the next card. **1**, **2**, and **3** pick a choice or a rating, and ⌥↑ and ⌥↓ move a line.
- **A no-AI drill opens an editor.** You have 5 minutes. When they're over, you can still finish, and the item comes back sooner. **Show the code** ends it.
- **An answered card stays** until you leave the page. It shows the right answer and the day the item comes back.
- **Skip freely.** A skipped item stays ready. **Too hard** moves it to a [learning session](../loops/learning.md), which asks it again after you learned more. When you're right, it's back here. Neither counts against you.
- **Filter** by repo.
- **Nothing ready:** "Nothing ready. Next item on Friday."

The "Practice items are ready" notification opens this page. [Flash rounds](#flash-rounds) and the [menu bar](../product/workspace.md#menu-bar) take items from the same list, review items only.

## Sources

A wrong item teaches a wrong fact, and you trust it because it came from your own work. So every item needs a source. These rules come from the technical-research skill. They are on by default for the Researcher, the Scribe, and every item.

- **Every item stores its source.** One of:
    - the code: file, lines, and commit
    - a test that proves the answer
    - an arm's error: its output, the change that fixed it, and the command that then passed
    - a doc link, with its tier and the version or date it describes
- **Source tiers.**
    - Tier 1: official docs, specs, changelogs, the code at a release tag, design proposals (PEPs, RFCs, KEPs, ADRs).
    - Tier 2: a short list of trusted engineering sources (company engineering blogs, SRE books, CNCF whitepapers).
    - Tier 3: everything else, always labeled.
    - Confirm product behavior (limits, defaults, config) in Tier 1.
- **Read the real code**, at the release tag. Not from memory, not the default branch.
- **`[AI INFERRED]`** marks anything the agent reasoned but didn't read in a source. tako doesn't make an item that rests only on inferred claims.
- **It ran.** For "predict the output" and "break it", the answer comes from a command that an arm ran, not from the model.
- **"Read this"** on every item: up to 3 pages that an arm read for this task, best first, with what to look for and how long it takes. With no page, it opens the source: the code or the test. It builds the habit of reading primary sources.
- **Flag bad items.** One tap removes the item. It doesn't count against you.
