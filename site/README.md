# Docs site

The code that turns this repo's Markdown into the [docs site](https://andresousadotpt.github.io/tako/). It holds no docs of its own. [ADR 0023](../docs/adrs/0023-docs-site.md) says why it works this way, and the [`docs` skill](../.agents/skills/docs/SKILL.md) says how to write a doc for it.

| Folder            | What's in it                                                                                |
| ----------------- | ------------------------------------------------------------------------------------------- |
| `src/repo-docs/`  | Find the files, read titles and the reading order, turn links into page links, list records |
| `src/pages/`      | The landing page and the Decisions page                                                     |
| `src/components/` | The glossary filter, the picture viewer, and the parts of a page that tako changes          |
| `src/styles/`     | tako's colors and fonts, and how text, tables, and lists look                               |

## Run it

```sh
make site
make check-site
```

- `make site` opens the site in your browser, and reloads it when you save a doc.
- `make check-site` runs the tests and builds the site. The build fails on a broken link and on a page no README links.

## Publish it

[pages.yml](../.github/workflows/pages.yml) builds the site on each push to `main` that changes it, then publishes it on GitHub Pages.
