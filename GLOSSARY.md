# Glossary

The words tako uses, A to Z.

| Term                   | Meaning                                                                                                                                                                 |
| ---------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **AI inferred**        | A mark (`[AI INFERRED]`) on anything an agent reasoned but didn't read in a source. → [Practice](docs/learning/practice.md#sources)                                     |
| **Area**               | One thing you can know: a concept or a code area. The learner model tracks you per area.                                                                                |
| **Arm**                | An agent with one job, like the Reader or the Writer. Arms run in parallel. → [Arms](docs/product/arms.md)                                                              |
| **Ask an agent**       | A button on every error. It opens a session with a message that holds everything an agent needs to debug it. → [Workspace](docs/product/workspace.md#ask-an-agent)      |
| **Auto**               | The default loop choice. tako picks a loop from what the prompt asks for. → [Pick a loop](docs/loops/README.md#pick-a-loop)                                             |
| **Base loop**          | The loop every other loop builds on: Intent → Predict → Delegate → Compare → Keep. → [Loops](docs/loops/README.md#the-base-loop)                                        |
| **Black box**          | Code you shipped but never reviewed, predicted, or wrote. → [Ledgers](docs/learning/model.md#ledgers)                                                                   |
| **Bot**                | An assistant you give a goal or a task. It works until the job is done. Bots don't have learning gates. → [Bots](docs/product/bots/README.md)                           |
| **Bot memory**         | A bot's own small files: the core index, facts, and episodes. → [Bot memory](docs/product/bots/memory.md)                                                               |
| **Brain map**          | A map of what you know, with two views: the graph (all repos) and the repo map (one repo). → [Brain map](docs/learning/model.md#brain-map)                              |
| **Bridge**             | A link in the graph from a concept you know in one repo to the same concept in code you never read.                                                                     |
| **Business knowledge** | Business rules and decisions that aren't in the code. You pin them, and tako keeps them per repo. → [Learner model](docs/learning/model.md#business-knowledge)          |
| **Calibration**        | How well your confidence matches your results.                                                                                                                          |
| **Code area**          | Part of one repo: a folder or a file, like `src/auth/`.                                                                                                                 |
| **Compare**            | The step where tako shows your guess next to the result. This is where you learn.                                                                                       |
| **Concept**            | Something you know that spans repos, like OAuth or a business rule.                                                                                                     |
| **Confidence**         | How sure you are of a guess: guessing, fairly sure, or certain. You set it before you see the result.                                                                   |
| **Custom arm**         | An arm you write yourself, as a file. It can take a default arm's place in every loop. → [Arms](docs/product/arms.md#custom-arms)                                       |
| **Custom loop**        | A loop you write yourself, or get from your team. → [Loops](docs/loops/README.md#custom-loops)                                                                          |
| **Default arm**        | An arm tako ships with: Splitter, Reader, Researcher, Writer, Tester, Reviewer, Skeptic, Coach, and Scribe. → [Arms](docs/product/arms.md#default-arms)                 |
| **Delegate**           | The step where arms do the work. You practice while you wait. → [Loops](docs/loops/README.md#the-base-loop)                                                             |
| **Delegation ratio**   | Per area, how much you predicted or wrote versus only approved. Shown, not enforced. → [Ledgers](docs/learning/model.md#ledgers)                                        |
| **Dose grid**          | Decides how much learning a task gets, from how well you know the area and how high the stakes are. → [Loops](docs/loops/README.md#how-much-learning-the-dose-grid)     |
| **Episode**            | A raw log of one bot run, kept in bot memory. → [Bot memory](docs/product/bots/memory.md#three-layers)                                                                  |
| **Explain back**       | You explain a change in one or two sentences, and the agent checks it.                                                                                                  |
| **Fact**               | One thing a bot remembers, in its own file. → [Bot memory](docs/product/bots/memory.md#three-layers)                                                                    |
| **Flash round**        | 3 quick practice items while arms run. → [Practice](docs/learning/practice.md#flash-rounds)                                                                             |
| **Fog of war**         | A new repo's map starts dark and lights up as you learn it.                                                                                                             |
| **FSRS**               | The schedule that brings practice items back over days and weeks. Anki uses it too.                                                                                     |
| **Gap**                | "I don't know this." A prediction with no answer, or the "Don't know" button. A signal, not a failure.                                                                  |
| **Gate**               | A stop before work goes on. Safety gates come from your agent. Learning gates (predict, explain back) are tako's.                                                       |
| **Ghost prediction**   | In the editor, the agent's version of the next line, shown only after you type yours.                                                                                   |
| **Global**             | Yours only, kept in `~/.tako`, and used in every repo. The opposite of repo. → [Global or repo](docs/product/sessions.md#global-or-repo)                                |
| **Graph**              | The brain map view of all your repos at once. Concepts are round nodes, code is square. → [Brain map](docs/learning/model.md#brain-map)                                 |
| **Heartbeat**          | A trigger that checks something until it changes, like a PR or a deploy.                                                                                                |
| **Intent**             | What kind of task a prompt is: feature, debug, research, learning, explore, refactor, or urgent. Auto uses it to pick a loop.                                           |
| **Keep**               | The last step of the base loop. tako decides what to save, and how. → [Loops](docs/loops/README.md#the-base-loop)                                                       |
| **Knowledge library**  | Repos and folders tako indexes, so you and your arms can search them. → [Workspace](docs/product/workspace.md#knowledge-library)                                        |
| **Learner model**      | tako's memory of you: what you know, per area. → [Learner model](docs/learning/model.md)                                                                                |
| **Learning debt**      | Reviews you skipped. tako offers to clear them in calm time.                                                                                                            |
| **Learning dial**      | How much learning tako adds, per repo or area: Learn, Balanced, or Ship. → [Risks](docs/planning/risks.md#people-skip-everything)                                       |
| **Learning session**   | A session only for learning, with no delivery pressure. → [Learning loop](docs/loops/learning.md)                                                                       |
| **Ledger**             | A list tako keeps about you, like the black box ledger or learning debt. → [Ledgers](docs/learning/model.md#ledgers)                                                    |
| **Level**              | Per area, how far you are: from "the agent shows you" to "you do it alone". The skill dial moves you up. → [Science](docs/learning/science.md#cognitive-apprenticeship) |
| **Loop**               | A list of stages, each with its arms, plus rules for when it runs and how much learning it adds. Other tools call this a workflow. → [Loops](docs/loops/README.md)      |
| **Loop canvas**        | A visual editor for a loop, like n8n. It edits the same YAML file. → [Custom loops](docs/loops/README.md#custom-loops)                                                  |
| **Note**               | Anything you want to keep, from you, a session, or a bot. → [Notes](docs/learning/notes.md)                                                                             |
| **Onboarding**         | The first-run tour of every feature, in your own repo. Skippable. → [Onboarding](docs/product/onboarding.md)                                                            |
| **Pet**                | Your tako. It shows what you know, not coins. An arm grows when you master an area. → [Motivation](docs/learning/motivation.md)                                         |
| **Practice item**      | A question made from your own gaps: a flashcard, a trace, a coding gap, and more. → [Practice](docs/learning/practice.md)                                               |
| **Predict**            | A quick guess you make before you see what the arms did.                                                                                                                |
| **Pretest**            | 2–3 quick questions before any teaching in a learning session. → [Learning loop](docs/loops/learning.md)                                                                |
| **Repo**               | A git repo, known by its git remote. Also where team-shared skills, arms, loops, and bots live. → [Sessions](docs/product/sessions.md)                                  |
| **Repo map**           | The brain map for one repo, as a treemap sized by lines of code.                                                                                                        |
| **Retro**              | One line at the end of a session: "What surprised you?"                                                                                                                 |
| **Schedule**           | A script or job that runs at set times, like cron. Same steps every time.                                                                                               |
| **Session**            | Where you work. It runs in one or more folders. There are no projects. → [Sessions](docs/product/sessions.md)                                                           |
| **Skill**              | A folder with a `SKILL.md` that teaches an agent how to do something. → [Workspace](docs/product/workspace.md#bring-your-own-agents)                                    |
| **Skill dial**         | Per area, how much the agent leaves for you to do. It moves with your results. → [Learner model](docs/learning/model.md#the-skill-dial)                                 |
| **Socratic mode**      | An option in the debug loop. The agent never gives the answer, only the next question. → [Debug loop](docs/loops/debug.md)                                              |
| **Source tier**        | How much to trust a source: 1 is official, 2 is trusted, 3 is everything else. → [Practice](docs/learning/practice.md#sources)                                          |
| **Speed budget**       | Speed targets tako must meet, like cold start under 300 ms. Measured in CI; missing one is a bug. → [ADRs](docs/adrs/README.md#speed-budget)                            |
| **Stage**              | One step of a loop, like Predict or Compare. Each stage names its arms.                                                                                                 |
| **Stakes**             | How costly a mistake would be. Auth, payments, migrations, concurrency, and deleting data are high stakes.                                                              |
| **Surprise**           | A wrong prediction. tako saves it as a practice item. Never called a fail.                                                                                              |
| **takod**              | tako's background daemon. It runs arms, bots, and schedules, and the app and the `tako` CLI talk to it. → [ADR 0002](docs/adrs/0002-process-model.md)                   |
| **Trigger**            | What starts a bot: you, a cron, a heartbeat, or a webhook.                                                                                                              |
| **Worktree**           | A separate copy of a repo for one task, so arms never touch your own files.                                                                                             |
| **Writing rule**       | Every arm keeps its messages interactive, short, and plain. → [Arms](docs/product/arms.md#the-writing-rule)                                                             |
