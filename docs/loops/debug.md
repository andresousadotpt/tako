# Debug loop

For finding and fixing a bug. It's the most valuable loop: research shows the biggest skill loss with AI is in debugging ([Learning science](../learning/science.md#evidence-how-you-use-ai-decides-whether-you-learn)).

1. You write a **hypothesis** first: "I think it's X because Y." Set your confidence.
2. Arms investigate **in parallel**: one tests your hypothesis, others test alternatives.
3. tako shows the evidence: which hypothesis survived, and what proved it.
4. The practice item isn't the fix. It's **the signal you missed**: "Which log line pointed to the race condition?"

**From an error:** [Ask an agent](../product/workspace.md#ask-an-agent) opens this loop, so you write a hypothesis there too. Arms start when you send the message. tako hides what they find until you answer or the time runs out.

**Socratic mode** (optional): the agent never gives the answer. It only asks the next question that narrows the search. Use it in areas you want to master.

← [All loops](README.md)
