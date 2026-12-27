import assert from "node:assert/strict";
import { test } from "node:test";
import { newestDates } from "./dates.ts";

test("each file gets the date of its newest commit", () => {
    const dates = newestDates("@200\n\ndocs/a.md\n@100\n\ndocs/a.md\ndocs/b.md\n");
    assert.deepEqual(dates.get("docs/a.md"), new Date(200_000));
    assert.deepEqual(dates.get("docs/b.md"), new Date(100_000));
});
