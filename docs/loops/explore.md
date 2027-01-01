# Explore loop

For a codebase you've never been in. The goal is **not** to understand all of it. It's to understand **enough for your goal**, then widen step by step. You follow one real path through the code yourself, and tako checks each hop.

To start one, type `/explore` and what you want to know, like `/explore what happens when two devices edit the same note offline`. In Auto, a prompt like "I'm new in this repo, how does sync work?" does the same.

It's a learning session, like the [Learning loop](learning.md), so it has the same six steps and the same [time](learning.md#the-time). It starts with 25 minutes.

1. **Pick**: your prompt is the goal. It sets the scope: fix a bug, build a feature, own a module, or review a pull request.
2. **Pretest**: you say where a request comes in, in your own words, while the Reader makes a map. Then the Coach asks 2–3 quick questions. A wrong answer is fine: it shows you what to look for.
3. **Do it**: you [trace one path](#trace-one-path) from start to end. Then you see the Reader's map in words, next to your first guess.
4. **Explain** what you found in one or two sentences. The Coach checks it.
5. **Review** up to 2 items you marked **Too hard** here, and up to 3 due items from other areas.
6. **Close** with one line: "What's still unclear?"

After that, the Splitter plans your next sessions, from what you found and what's still unclear: 3 to 6 steps of 15 to 30 minutes, only what your goal needs. Each step ends with a small check.

## Trace one path

[Here's how it looks](../../design/previews/practice-and-learning/272-trace.png).

The Reader picks one path for your goal, like a write from the client to the row in the database. It has 3 to 6 hops. The **Map** tab shows the files that matter, with a column for each repo.

1. **Read the question,** like "Where does it compare versions?"
2. **Look in the code.** Click a file on the map, and press **Read it** to open it.
3. **Answer.** Press **It's here** on the file. Or type the file, or the name of the function, in the message box.

| You                     | What happens                          |
| ----------------------- | ------------------------------------- |
| Find it                 | The hop lights up, and the next comes |
| Miss once               | You try once more                     |
| Miss twice              | tako shows the hop, and you go on     |
| Press **Hint**          | You learn how to look, not where      |
| Press **Show me**       | tako shows the hop, and you go on     |
| Press Esc, with no text | The rest of the path shows            |

- **You can ask.** Anything else you type goes to the Reader. It doesn't give the next hop away.
- **Your first guess comes back.** When a hop speaks against it, tako says so once you found that hop.
- **What you find counts** in your [learner model](../learning/model.md), and lights up in the [brain map](../learning/model.md#brain-map). There, a new repo starts as **fog of war**.
- **A skip makes no learning debt,** as in each learning session.

## After the session

- **Start it** opens a new session with a first small change in the message box: a task near your goal, with a low risk. You send it when you're ready.
- **Write a learning test** for what you think the code does, and run it. If the code disagrees with you, you learned something.
- **Learn the "why".** For strange code, the Reader finds the reason in the git history, the docs, and the ADRs, and names the commit or the file. It also says who knows this area best, so you know who to ask.
- **Widen.** As your goal grows, start an Explore loop for the next ring of code.

## Good to know

- **With the [learning dial](../product/settings.md) on Ship,** you get only the Reader's map in words and the plan. No questions, no trace, and no time limit.
- **When the Reader finds no path,** you go on with its map in words and the questions after it.
- **When the time is up,** you finish your hop, and tako shows the rest. Then the explain back and the close are left.

Why this order: see [Learning science › Reading unfamiliar code](../learning/science.md#reading-unfamiliar-code).

← [All loops](README.md)
