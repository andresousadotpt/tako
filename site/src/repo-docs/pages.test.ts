import assert from "node:assert/strict";
import { test } from "node:test";
import { shortLabel } from "./labels.ts";
import { type Page, parsePage } from "./pages.ts";
import { listRecords } from "./records.ts";

function page(path: string, markdown: string): Page {
    const parsed = parsePage(path, markdown);
    assert.ok(parsed);
    return parsed;
}

const accepted = "# 0002 Process model: the `takod` daemon\n\n**Status:** Accepted · 2026-12-18 · Changed 2026-12-19\n";

test("the title comes from the heading, and the body doesn't repeat it", () => {
    const { title, body } = page("docs/loops/debug.md", "# Debug `loop`\n\nText.\n");
    assert.equal(title, "Debug loop");
    assert.equal(body, "\nText.\n");
});

test("ids follow the folders, and a README is its folder", () => {
    assert.equal(page("docs/README.md", "# A").id, "overview");
    assert.equal(page("GLOSSARY.md", "# A").id, "glossary");
    assert.equal(page("docs/product/bots/README.md", "# A").id, "product/bots");
    assert.equal(page("crates/redact/rules/README.md", "# A").id, "code/crates/redact/rules");
    assert.equal(page(".github/about.md", "# .github").title, "Checks");
});

test("a Markdown file on no list fails and is named", () => {
    assert.throws(() => parsePage("ROADMAP.md", "# Roadmap"), /ROADMAP\.md isn't on the docs site/);
    assert.equal(parsePage("CLAUDE.md", "Read AGENTS.md"), undefined);
});

test("a page with no title fails", () => {
    assert.throws(() => parsePage("docs/loops/new.md", "Text"), /docs\/loops\/new\.md doesn't start with a "# Title"/);
});

test("a record with no Status line fails", () => {
    assert.throws(() => parsePage("docs/adrs/0099-new.md", "# 0099 New"), /0099-new\.md needs a line like/);
});

test("a record has its number, status, date, and the summary from the README", () => {
    const record = page("docs/adrs/0002-process-model.md", accepted);
    const readme = page("docs/adrs/README.md", "# ADRs\n\n| [0002](0002-process-model.md) | A daemon, `takod` | Accepted |\n");
    assert.deepEqual(listRecords([readme, record]), [
        {
            id: "adrs/0002-process-model",
            kind: "ADR",
            number: "0002",
            title: "Process model: the takod daemon",
            status: "Accepted",
            date: "2026-12-18",
            summary: "A daemon, takod",
            url: "/tako/adrs/0002-process-model/",
        },
    ]);
});

test("a record that isn't in its README's table fails", () => {
    const record = page("docs/adrs/0002-process-model.md", accepted);
    const readme = page("docs/adrs/README.md", "# ADRs\n");
    assert.throws(() => listRecords([readme, record]), /0002-process-model\.md needs a row in the table of docs\/adrs\/README\.md/);
});

test("sidebar labels are short", () => {
    assert.equal(shortLabel(page("docs/adrs/0002-process-model.md", accepted)), "0002 Process model");
    const long = "# 0020 Agent profiles pass deny rules and isolation through `_meta`\n\n**Status:** Accepted · 2026-12-19\n";
    assert.equal(shortLabel(page("docs/adrs/0020-profile-delivery.md", long)), "0020 Profile delivery");
});
