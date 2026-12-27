import assert from "node:assert/strict";
import { test } from "node:test";
import { type LinkMap, resolveLink, rewriteLinks } from "./links.ts";
import { foldersOf } from "./repository.ts";

const GITHUB = "https://github.com/andresousadotpt/tako";
const files = [
    "README.md",
    "crates/app/src/main.rs",
    "design/mockups.figcraft",
    "design/previews/terminal/68-shell.png",
    "docs/learning/model.md",
    "docs/product/bots/README.md",
];
const page = (path: string, id: string, ...anchors: string[]) =>
    [path, { path, id, anchors: new Set(anchors) }] as const;
const map: LinkMap = {
    files: new Set(files),
    folders: foldersOf(files),
    pages: new Map([
        page("docs/learning/model.md", "learning/model", "friction", "here"),
        page("docs/product/bots/README.md", "product/bots"),
    ]),
};
const from = "docs/learning/model.md";

function urlOfLink(href: string): string {
    const resolved = resolveLink(href, from, map);
    assert.ok("url" in resolved, `${href} is broken`);
    return resolved.url;
}

function problemOf(href: string): string {
    const resolved = resolveLink(href, from, map);
    assert.ok("problem" in resolved, `${href} isn't broken`);
    return resolved.problem;
}

test("a link to a page gets the base and keeps its anchor", () => {
    assert.equal(urlOfLink("model.md#friction"), "/tako/learning/model/#friction");
    assert.equal(urlOfLink("#here"), "#here");
});

test("a link to a folder goes to its README", () => {
    assert.equal(urlOfLink("../product/bots/README.md"), "/tako/product/bots/");
    assert.equal(urlOfLink("../product/bots/"), "/tako/product/bots/");
});

test("a design preview comes from the site", () => {
    assert.equal(
        urlOfLink("../../design/previews/terminal/68-shell.png"),
        "/tako/design/previews/terminal/68-shell.png",
    );
});

test("everything else in the repo goes to GitHub", () => {
    assert.equal(urlOfLink("../../README.md#status"), `${GITHUB}/blob/main/README.md#status`);
    assert.equal(urlOfLink("../../design/mockups.figcraft"), `${GITHUB}/blob/main/design/mockups.figcraft`);
    assert.equal(urlOfLink("../../crates/app/src"), `${GITHUB}/tree/main/crates/app/src`);
});

test("external links stay as they are", () => {
    assert.equal(urlOfLink("https://example.com/a?b=c#d"), "https://example.com/a?b=c#d");
    assert.equal(urlOfLink("mailto:a@example.com"), "mailto:a@example.com");
});

test("a missing file, preview, or heading is a problem", () => {
    assert.equal(problemOf("gone.md"), "no such file in the repo");
    assert.equal(problemOf("../../design/previews/terminal/99-gone.png"), "no such file in the repo");
    assert.equal(problemOf("model.md#gone"), 'docs/learning/model.md has no heading "#gone"');
    assert.equal(problemOf("#gone"), 'docs/learning/model.md has no heading "#gone"');
    assert.equal(problemOf("../../../outside.md"), "no such file in the repo");
});

test("rewriting names the source file and the link, and leaves code alone", () => {
    const html = '<p><a class="x" href="gone.md">a</a> <a href="model.md">b</a> <code>&lt;a href="gone.md"&gt;</code></p>';
    const { html: rewritten, problems } = rewriteLinks(html, from, map);
    assert.deepEqual(problems, ["docs/learning/model.md: gone.md (no such file in the repo)"]);
    assert.match(rewritten, /href="\/tako\/learning\/model\/"/);
});
