---
name: writing-style
description: tako's writing style. Simple, short, plain English (ISO 24495-1, KISS, less is more). Use whenever you write or edit text in this repo: README, docs, AGENTS.md, skills, glossary rows, UI text, error messages, arm prompts, practice items, commit messages, and your replies to the user.
---

# Writing style

Write so a busy developer understands it on the first read. Simple beats clever. Less is more.

## How to use this skill

1. Load it before you write.
2. Write the text with the rules below.
3. Before you say the work is done, read the final text and go through the [checklist](#checklist). Fix what fails.
4. Do step 3 after every edit, even a small one.

Loading the skill isn't enough. The checklist is the step that counts.

## The four plain-language principles (ISO 24495-1)

1. **Relevant**: readers get what they need. Cut what they don't.
2. **Findable**: readers can find it fast. Clear headings, the main point first.
3. **Understandable**: readers understand it the first time.
4. **Usable**: readers can act on it.

## Rules

- **Main point first.** Then details, only if needed.
- **Short sentences.** One idea per sentence. Aim for under 20 words.
- **American English.** "color", not "colour". "behavior", not "behaviour".
- **Common words.** "use", not "utilize". "start", not "initiate".
- **No slang or idioms.** "old terms", not "dead terms". "a list", not "a running list".
- **Be exact.** "a word with a special meaning in tako", not "a word with a tako meaning".
- **Active voice.** "The arm writes the code", not "The code is written by the arm".
- **Talk to the reader.** Use "you".
- **Name who decided.** "@username decided", never "You decided". See [Who decided](../../../AGENTS.md#who-decided).
- **Use glossary names.** Every tako term comes from [GLOSSARY.md](../../../GLOSSARY.md). No synonyms.
- **Explain a term the first time** you use it. Or don't use it.
- **Say it once.** Don't repeat a list or a point in the next line.
- **Match the text around it.** A new row, list item, or section follows the pattern of the ones next to it.
- **Show, don't describe.** A code block, a table, or an example beats a paragraph.
- **Lists for steps and options.** Numbered for steps, bullets for the rest.
- **No filler.** Drop "basically", "simply", "in order to", "it is important to note that".
- **Cut what you can.** If a sentence or section can go without losing meaning, remove it.

## Replies to the user

Your replies follow the same rules. Say what you did and what the user needs to know. Leave out the rest.

## Before and after

| Before                                                                            | After                                               |
| --------------------------------------------------------------------------------- | --------------------------------------------------- |
| In order to facilitate the learning process, the system will utilize predictions. | tako asks you to predict first. It helps you learn. |
| It should be noted that cards may become stale.                                   | Cards can go out of date.                           |
| The configuration is loaded by the application at startup.                        | The app loads the config when it starts.            |
| When tako drops a thing, remove dead terms.                                       | When tako drops a thing, remove its row.            |

## Checklist

Before you say the work is done, read the final text once and check:

- [ ] The main point is in the first sentence or line.
- [ ] No sentence needs a second read.
- [ ] Every term is common, explained, or in the glossary.
- [ ] No slang, idioms, or vague phrases.
- [ ] Nothing is said twice.
- [ ] It matches the pattern of the text around it.
- [ ] Nothing left that the reader doesn't need.
