import assert from "node:assert/strict";
import { test } from "node:test";
import { readContents } from "./contents.ts";
import { type Page, parsePage } from "./pages.ts";

const CONTENTS = `# Overview

## Principles

- One.

## What tako does

For users.

### The basics

| Page                          | What you learn       |
| ----------------------------- | -------------------- |
| [What tako is](product/README.md) | What it's \`for\`  |
| [Settings](product/settings.md) | Your defaults       |
| [Bots](product/bots/README.md) | An assistant        |

### Loops

| Page | What you learn |
| --- | --- |
| [Loops](loops/README.md) | How work turns into learning |
`;

const FILES: Record<string, string> = {
    "docs/README.md": CONTENTS,
    "docs/product/README.md": "# Product\n\n[Settings](settings.md) [Bots](bots/README.md)",
    "docs/product/settings.md": "# Settings",
    "docs/product/bots/README.md": "# Bots\n\n[Memory](memory.md)",
    "docs/product/bots/memory.md": "# Bot memory",
    "docs/loops/README.md": "# Loops\n\nSee [the last](a.md).\n\n| [Feature](z.md) | New |\n| [Last](a.md) | Old |\n",
    "docs/loops/a.md": "# A",
    "docs/loops/z.md": "# Z",
};

function pagesOf(changes: Record<string, string> = {}): Page[] {
    return Object.entries({ ...FILES, ...changes }).map(([path, markdown]) => parsePage(path, markdown)!);
}

test("the halves, groups, and rows follow docs/README.md", () => {
    const [half, ...others] = readContents(pagesOf());
    assert.equal(others.length, 0);
    assert.equal(half.label, "What tako does");
    assert.equal(half.intro, "For users.");
    assert.deepEqual(
        half.groups.map(({ label, rows }) => [label, rows.map((row) => row.label)]),
        [
            ["The basics", ["What tako is", "Settings", "Bots"]],
            ["Loops", ["Loops"]],
        ],
    );
    assert.equal(half.groups[0].rows[0].whatYouLearn, "What it's for");
});

test("a folder comes in the order of its README's table, not of the alphabet or the text", () => {
    const loops = readContents(pagesOf())[0].groups[1].rows[0];
    assert.deepEqual(loops.folder.map(({ page }) => page.path), ["docs/loops/z.md", "docs/loops/a.md"]);
});

test("a README whose pages are listed one by one doesn't bring in its folder", () => {
    const [product, , bots] = readContents(pagesOf())[0].groups[0].rows;
    assert.deepEqual(product.folder, []);
    assert.deepEqual(bots.folder.map(({ page }) => page.path), ["docs/product/bots/memory.md"]);
});

test("records stay in number order", () => {
    const status = "\n\n**Status:** Accepted · 2026-12-18\n";
    const pages = pagesOf({
        "docs/README.md": `${CONTENTS}\n### Decisions\n\n| [ADRs](adrs/README.md) | Why |\n`,
        "docs/adrs/README.md": "# ADRs\n\n| [0002](0002-b.md) | B |\n| [0001](0001-a.md) | A |\n",
        "docs/adrs/0001-a.md": `# 0001 A${status}`,
        "docs/adrs/0002-b.md": `# 0002 B${status}`,
    });
    const [adrs] = readContents(pages)[0].groups[2].rows;
    assert.deepEqual(adrs.folder.map(({ page }) => page.id), ["adrs/0001-a", "adrs/0002-b"]);
});

test("a README nothing links goes under its nearest listed README, outside docs/", () => {
    const pages = pagesOf({
        "docs/README.md": `${CONTENTS}\n### Code\n\n| [Crates](../crates/README.md) | Code |\n`,
        "crates/README.md": "# Crates",
        "crates/app/src/tags/README.md": "# Tags",
    });
    const [crates] = readContents(pages)[0].groups[2].rows;
    assert.deepEqual(crates.folder.map(({ page }) => page.id), ["code/crates/app/src/tags"]);
});

test("a page its README doesn't link fails with both files", () => {
    assert.throws(
        () => readContents(pagesOf({ "docs/loops/new.md": "# New" })),
        /docs\/loops\/new\.md has no link in docs\/loops\/README\.md/,
    );
});

test("a page docs/README.md doesn't reach fails and is named", () => {
    assert.throws(
        () => readContents(pagesOf({ "docs/guides/README.md": "# Guides" })),
        /Not reached from docs\/README\.md: docs\/guides\/README\.md/,
    );
});

test("a page listed twice, or a row with no page, fails", () => {
    const twice = CONTENTS + "| [Again](product/settings.md) | Same |\n";
    assert.throws(() => readContents(pagesOf({ "docs/README.md": twice })), /lists docs\/product\/settings\.md twice/);
    const unknown = CONTENTS + "| [Gone](gone.md) | Nothing |\n";
    assert.throws(() => readContents(pagesOf({ "docs/README.md": unknown })), /lists gone\.md, which isn't a page/);
});
