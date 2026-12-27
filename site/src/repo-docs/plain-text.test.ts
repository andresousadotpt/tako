import assert from "node:assert/strict";
import { test } from "node:test";
import { firstParagraph, withoutInlineMarkdown } from "./plain-text.ts";

test("inline Markdown becomes plain text", () => {
    assert.equal(withoutInlineMarkdown("Run `takod` with **[ACP](a.md)** and _care_"), "Run takod with ACP and care");
});

test("names with underscores and paths stay whole", () => {
    assert.equal(withoutInlineMarkdown("`_meta` and `use_own` in `~/.tako`"), "_meta and use_own in ~/.tako");
});

test("the description skips the status, headings, tables, lists, and code", () => {
    const body = "**Status:** Accepted · 2026-12-18\n\n## Context\n\n- one\n\n| a | b |\n\n```\ncode\n```\n\nThe real text.";
    assert.equal(firstParagraph(body), "The real text.");
});

test("the description prefers a paragraph that doesn't introduce a list", () => {
    assert.equal(firstParagraph("It follows these docs:\n\n- a\n\nThe point."), "The point.");
});

test("a long description ends after a sentence", () => {
    const description = firstParagraph(`One sentence. ${"word ".repeat(60)}`);
    assert.equal(description, "One sentence.");
});

test("a page with no paragraph has no description", () => {
    assert.equal(firstParagraph("## Only a heading"), undefined);
});
