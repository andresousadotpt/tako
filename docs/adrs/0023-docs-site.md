# 0023 Docs site: Starlight on GitHub Pages

**Status:** Accepted · 2026-12-27

## Context

tako has over 100 Markdown files: what tako does, and why and how it's built. On GitHub you read them one file at a time, with no search across them, no index, and no list of decisions.

They need a place where anyone can read them, find a decision, and look up a term. Two things limit the choice:

- **Agents and people edit the files in the repo.** They must stay plain Markdown that also reads well on GitHub.
- **CI follows [ADR 0011](0011-ci-security.md).** Code from a package never runs next to a write token.

## Decision

Build one docs site from the repo's Markdown with [Starlight](https://starlight.astro.build), and publish it on GitHub Pages from a workflow. On 2026-12-27, @andresousadotpt asked for the site, for GitHub Pages, and for every doc in the repo to be on it. They accepted Starlight the same day, after they saw the site.

- **The repo stays the source.** The site has no text of its own, except the landing page and short labels. `site/` holds the code that reads the files.
- **No frontmatter.** The site takes the title from the first heading and the description from the first paragraph.
- **One site, two halves:** "What tako does" and "How tako is built". @andresousadotpt asked for one site for both readers, in reading order.
- **The READMEs set the order.** [docs/README.md](../README.md) sets the groups, and each folder's README sets its pages. A page that no README links fails the build.
- **Every decision in one list.** The Decisions page lists each ADR, RFC, and TDD with its status and date.
- **A broken link fails the build.** So does a Markdown file that's neither published nor on the list of files left out.
- **tako's look:** the colors and fonts from [TDD 0009](../tdds/0009-theme.md), in light and dark.
- **Two jobs publish it.** The build job runs the packages with a read-only token. The deploy job runs only GitHub's own action, and it alone can write to Pages.

## Options

| Option                             | Verdict                                                                                                                                         |
| ---------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------- |
| **Starlight**                      | **Chosen.** Search, sidebar, and light and dark built in. Astro's content loaders can read files outside the site, so the docs stay as they are |
| Rspress                            | No: also a good look, but it's built around MDX and React, and tako's docs need neither                                                         |
| VitePress                          | No: Vue runs on every page, and the look needs more work of our own `[AI INFERRED]`                                                             |
| mdBook                             | No: one hand-kept list of pages, and a plain look `[AI INFERRED]`                                                                               |
| Keep reading on GitHub             | No: no search across the docs, and no list of decisions                                                                                         |
| Copy the docs into a separate site | No: two copies of each text, and one goes out of date                                                                                           |

## Consequences

- **Good:** one link to every doc, every decision, and every term, with search.
- **Good:** CI finds broken links between docs, which nothing checked before.
- **Cost:** npm packages to keep up to date. Dependabot does it weekly.
- **Cost:** the site is about 65 MB, most of it mockups. GitHub's limit for a site is 1 GB.
- **Risk:** Starlight is before 1.0, so an update can break the site. The version is pinned, and CI builds the site before an update lands. The docs don't depend on Starlight, so another tool can replace it.

## Sources

- Starlight: https://starlight.astro.build/
- Astro content loaders: https://docs.astro.build/en/reference/content-loader-reference/
- Starlight 0.43.3 and its changes: https://github.com/withastro/starlight/blob/main/packages/starlight/CHANGELOG.md
- Rspress: https://rspress.rs/guide/start/introduction
- VitePress: https://vitepress.dev/guide/what-is-vitepress
- GitHub Pages limits (read 2026-12-27): https://docs.github.com/en/pages/getting-started-with-github-pages/github-pages-limits
- Publish Pages from a workflow: https://docs.github.com/en/pages/getting-started-with-github-pages/using-custom-workflows-with-github-pages
