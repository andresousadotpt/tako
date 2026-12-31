# Debug loop

For finding and fixing a bug. It's the most valuable loop: research shows the biggest skill loss with AI is in debugging ([Learning science](../learning/science.md#evidence-how-you-use-ai-decides-whether-you-learn)).

1. You write a **hypothesis** first: "I think it's X because Y." Set your confidence.
2. Arms investigate **in parallel**: one tests your hypothesis, others test alternatives. At most 4 work at once, and the next idea starts when one ends. The arm that fixes the bug gets the diff of each idea, so it can take over the test that shows the bug.
3. The [**Evidence** tab](../../design/previews/fix-an-error/243-evidence.png) shows what each arm found, and where. The cause comes first. Click a source to open the file at that line.
4. You see your hypothesis next to the cause. When no idea is proven, your guess counts for nothing.
5. The practice item isn't the fix. It's **the signal you missed**: "Which log line pointed to the race condition?"

**From an error:** [Ask an agent](../product/workspace.md#ask-an-agent) opens this loop, so you write a hypothesis there too. Arms start when you send the message. tako hides what they find until you answer or the time runs out.

## Socratic mode

A loop of its own, for areas you want to master. Start your prompt with `/socratic`.

1. You guess the cause first. Then the **Coach** reads the code. It never gives you the answer. It only asks the next question that narrows the search.
2. You answer in its thread, for as long as you need.
3. You find the cause, fix it, and press **Continue**.
4. The **Tester** checks that the bug is gone.

← [All loops](README.md)
