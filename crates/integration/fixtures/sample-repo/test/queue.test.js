import assert from "node:assert/strict";
import { test } from "node:test";

import { Queue } from "../src/queue.js";

test("runs the jobs in order", async () => {
    const queue = new Queue();
    const order = [];
    queue.push(async () => order.push("first"));
    queue.push(async () => order.push("second"));

    await queue.drain();

    assert.deepEqual(order, ["first", "second"]);
    assert.equal(queue.size, 0);
});

test("tries a failed job again", async () => {
    const queue = new Queue();
    let calls = 0;
    queue.push(async () => {
        calls += 1;
        if (calls < 2) {
            throw new Error("not yet");
        }
        return "done";
    });

    const [result] = await queue.drain();

    assert.deepEqual(result, { ok: true, value: "done" });
});
