# Learning science

The research behind tako's design. Each entry: what the research says, then what tako does with it.

## Evidence: how you use AI decides whether you learn

- **[Shen and Tamkin, 2026](https://arxiv.org/abs/2601.20245)**: developers who learned a new library with AI scored about 15 points lower on a quiz than those without it. AI didn't make them significantly faster. Debugging showed the biggest gap. See [How people used the AI](#how-people-used-the-ai).
- **[Bastani et al., PNAS, 2025](https://knowledge.wharton.upenn.edu/article/without-guardrails-generative-ai-can-harm-education/)**: plain GPT-4 helped students practice, but they did about 17% worse on the exam without it. A tutor version with guardrails removed the harm.
- **METR, 2025**: experienced developers were about 19% slower with AI, but believed they were about 20% faster. People can't judge their own speed or understanding, so tako measures instead of asking.

**So:** learning must be part of the work, not a tax added after it.

### How people used the AI

[Shen and Tamkin](https://arxiv.org/abs/2601.20245) watched how each person in the AI group worked, and compared it with their quiz score:

| What they did                                       | People | Score |
| --------------------------------------------------- | ------ | ----- |
| Got code from the AI, then asked questions about it | 2      | 86%   |
| Asked for code and an explanation together          | 3      | 68%   |
| Asked only about concepts, and fixed errors alone   | 7      | 65%   |
| Handed over all the code                            | 4      | 39%   |
| Began with questions, then handed over the code     | 4      | 35%   |
| Asked the AI to debug or check, again and again     | 4      | 24%   |

- **Errors teach.** People without AI hit 3 errors, and people with AI hit 1 (medians). The authors think that solving those errors is what taught them.
  → tako turns some of the arms' errors into [practice items](practice.md#errors-that-arms-fix).
- **People drift.** Some asked questions at first, then stopped thinking about the code.
  → When you skip a question type, tako tries a faster one before it asks less. See [Friction](model.md#friction).
- **Debugging is its own ability.** It had the biggest gap.
  → The learner model tracks [debugging apart from understanding and reading code](model.md#three-abilities).
- **Typing isn't thinking.** People who typed the AI's code by hand scored about the same as people who pasted it.
  → A [blank](model.md#the-skill-dial) needs a decision from you.

**Limits:** 52 people, one Python library, about an hour, and a chat assistant, not agents. The groups in the table are small, and people chose how they worked. So the table gives hints, not proof.

## How people learn

**ICAP (Chi & Wylie, 2014).** Activities ranked by how much they teach: Passive (read) < Active (highlight, reorder) < Constructive (make a guess, an explanation, code) < Interactive (you explain, the agent pushes back, you fix it).
→ Every learning moment in tako is Constructive or Interactive. A feature that only shows text is at the bottom. That's why a "learn mode" that explains each change isn't enough.

**Generation effect.** You remember what you produce better than what you read.
→ Predict before the reveal: "Which files will this touch?", "How would you fix this?"

**Pretesting effect.** Guessing before you learn helps you remember the answer, even when the guess is wrong.
→ Wrong guesses aren't failures. The UI says so.

**Prediction error.** Surprise is when learning happens.
→ tako points out where your guess and the agent's approach differed: "You expected a new table. It reused sessions because…"

**Hypercorrection (Butterfield & Metcalfe, 2001).** Mistakes made with high confidence get corrected and remembered better than unsure ones. Some come back later, so they need review.
→ Confidence decides what becomes a practice item. See [Practice](practice.md#when-an-item-is-made).

**Retrieval practice.** Recalling something strengthens memory more than re-reading it. It also helps understanding: it beat concept mapping even on reasoning questions (Karpicke & Blunt, 2011).
→ Save questions, not explanations. Items come from your own wrong predictions, not a generic summary.

**Spacing.** Reviews spread over time beat cramming.
→ Practice happens while arms run, scheduled with FSRS.

**Interleaving.** Mixed practice beats blocks of one topic.
→ Review sessions mix concepts across areas and repos.

**Elaboration and self-explanation (Chi).** Explaining "why" in your own words makes it stick.
→ The explain back gate: for risky changes, one sentence on why it's safe. The agent checks it. One sentence only; long answers become a chore.

**Worked examples, fading, expertise reversal.** Beginners learn best from worked examples (Sweller). Help should then fade step by step (Renkl). For experts, the same detailed help gets in the way (Kalyuga).
→ The skill dial is per area and moves on its own. A fixed setting is wrong after a few weeks.

**Productive failure (Kapur).** Trying a problem before being taught, even failing, leads to deeper understanding.
→ In an area you're learning: a short attempt (about 5 minutes) before the Writer runs. Then both versions side by side.

**Metacognition and calibration.** Knowing what you don't know, and whether your confidence is right.
→ The brain map shows what you predicted, reviewed, or wrote, and what's a black box. Calibration: "When you say you're certain, you're right 55% of the time."

**Desirable difficulty and the fluency trap (Bjork).** Some difficulty helps learning, but it _feels_ worse. Learners rate it as less effective even when it works better.
→ Users will feel slower. tako shows proof of progress. See [Motivation](motivation.md#show-progress-with-real-numbers).

**Two kinds of knowledge.** Codebase knowledge goes wrong when the code changes. Concepts stay true.
→ Items are tied to code and turn into "what changed?" questions. See [Practice](practice.md#items-tied-to-code).

## Cognitive apprenticeship

How masters teach apprentices (Collins, Brown & Newman, 1989). The skill dial moves you through these levels, per area:

| Level        | In tako                                       |
| ------------ | --------------------------------------------- |
| Modeling     | The agent does it and explains its reasoning. |
| Coaching     | The agent watches you do it and gives hints.  |
| Scaffolding  | The agent leaves blanks for you to write.     |
| Articulation | You explain it back.                          |
| Reflection   | You compare your prediction with the result.  |
| Exploration  | You do it alone. The agent only reviews.      |

## Learning to read code

From computing education:

- **PRIMM**: Predict → Run → Investigate → Modify → Make. Almost exactly tako's base loop.
- **Parsons problems**: put shuffled lines of code in order. 30 seconds, good while arms run. tako builds them from real diffs.
- **Code tracing**: "What does this return for input X?" Reading code comes before writing it.

## Reading unfamiliar code

The basis for the [explore loop](../loops/explore.md):

- Experts read code top-down: they guess what the program does, then look for signs that confirm or reject the guess (Brooks, 1983).
- Most developers learn code as they need it. Those who build a systematic picture of how parts connect make better changes (Littman et al., 1987). So: only what your goal needs, but learned systematically.
- Developers' questions follow an order: find a starting point → expand from it → understand a group of related code → understand how groups connect (Sillito, Murphy & De Volder, 2006). The explore plan follows the same order.
- Learning tests (Michael Feathers calls them characterization tests): write a test to check what you think the code does.

## Other references

- Roediger & Karpicke, 2006: the testing effect.
- Dunlosky et al., 2013: practice testing and spaced practice are the most useful study methods.
- Wilson et al., 2019: "The Eighty Five Percent Rule for optimal learning".
- Butterfield & Metcalfe, [2006](https://link.springer.com/article/10.1007/s11409-006-6894-z): why hypercorrection happens. [Persistence over a week](https://pubmed.ncbi.nlm.nih.gov/21989771/).
- [FSRS](https://github.com/open-spaced-repetition): the spaced-repetition algorithm.

Some of these citations come from memory. Check them before you quote them.
