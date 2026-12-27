---
name: docs
description: How to write, change, move, or remove a doc so it works on GitHub and on the docs site. Use whenever you touch a Markdown file in this repo, except a skill.
---

# Docs

Every doc is a plain Markdown file in the repo. The [docs site](https://andresousadotpt.github.io/tako/) is built from the same files, so you never write a text twice. [ADR 0023](../../../docs/adrs/0023-docs-site.md) says why.

## Pick the place

The site has two halves. Decide who reads the doc first.

| Half              | Who reads it                | What's in it                                                                                                                       |
| ----------------- | --------------------------- | ---------------------------------------------------------------------------------------------------------------------------------- |
| What tako does    | Anyone who uses tako        | `docs/product/`, `docs/loops/`, `docs/learning/`, and the glossary                                                                 |
| How tako is built | Anyone who builds or checks | ADRs, RFCs, and TDDs, `docs/planning/`, `design/`, the READMEs next to the code, and the files for contributors at the repo's root |

- **What tako does** has no crate names, file paths in `crates/`, or protocol messages. Link to the TDD for those.
- **A decision** goes in an ADR, an RFC, or a TDD, so it shows on the site's Decisions page. Use the [`adr`](../adr/SKILL.md), [`rfc`](../rfc/SKILL.md), or [`tdd`](../tdd/SKILL.md) skill.

## Put it in reading order

What to read first comes first. The site's sidebar and its previous and next links follow the READMEs, not the alphabet.

- **[docs/README.md](../../../docs/README.md)** sets the groups and their order. It goes from what tako is, to the basics, to daily work, to settings, and then to how tako is built.
- **A folder's `README.md`** sets the order inside the folder: the order of the links in its table.
- **When you add a page,** ask "What must someone know before they read this?" Put its row after those pages. ADRs, RFCs, and TDDs go by number.
- **Explain a term before you use it,** or link to its page. A reader who starts at the top should never meet a word that no page explained.

## Write it so the site can read it

1. **Start with one `# Title`.** It's the page's title and its name in the sidebar, so keep it short. The site has no other place for it: never add frontmatter.
2. **Then one plain paragraph** that says what the page is about. The site shows it in search results and lists.
3. **Use `##` and `###` in order.** They make the "On this page" list. Don't use a second `#`.
4. **Link with relative paths,** like `[Practice](practice.md#formats)`. The site turns them into page links. Never link to the site from a doc.
5. **Link the mockup's PNG** when you talk about a screen. It opens on the page.
6. **Keep tables narrow.** Up to 4 columns, with short cells. Put long text under the table.
7. **No HTML.** Plain Markdown only.

A record needs its status line right under the title, like `**Status:** Accepted · 2026-12-27`, and a row in its folder's README. The Decisions page reads both.

## Add, move, or remove a page

- **A new file** needs a row in its folder's README. Without one, the build fails.
- **A new folder** needs a `README.md`. It's the folder's Overview page, with a table that links each file. Then add a row for the folder in `docs/README.md`.
- **When you move, rename, or remove a file or a heading,** fix every link to it. The old web address stops working.

## Check it

```sh
make check-site
make site
```

- `make check-site` fails on a broken link, a missing heading, a missing picture, a record with no status, and a Markdown file the site doesn't know.
- `make site` opens the site on your Mac. It reloads when you save.

## Checklist

- [ ] The page is in the right half, and in the folder of its topic.
- [ ] It starts with one short title and one plain paragraph.
- [ ] Links are relative.
- [ ] Its folder's README links to it, in the place where someone should read it.
- [ ] `make check-md` and `make check-site` pass.
