import { join } from "node:path";
import { pathToFileURL } from "node:url";
import type { Loader, LoaderContext } from "astro/loaders";
import { lastUpdatedDates } from "./dates.ts";
import { type LinkMap, rewriteLinks } from "./links.ts";
import { listPages, type Page } from "./pages.ts";
import { foldersOf, mainBranch, repoFiles, repoRoot, repoUrl } from "./repository.ts";

type Rendered = Awaited<ReturnType<LoaderContext["renderMarkdown"]>>;
type RenderedPage = { page: Page; rendered: Rendered };

const TOP_OF_THE_PAGE = "_top";
const WAIT_FOR_MORE_CHANGES_MS = 50;

function anchorsOf({ metadata }: Rendered): Set<string> {
    return new Set([TOP_OF_THE_PAGE, ...(metadata?.headings ?? []).map((heading) => heading.slug)]);
}

function linkMapOf(pages: RenderedPage[], files: string[]): LinkMap {
    return {
        files: new Set(files),
        folders: foldersOf(files),
        pages: new Map(
            pages.map(({ page, rendered }) => [
                page.path,
                { path: page.path, id: page.id, anchors: anchorsOf(rendered) },
            ]),
        ),
    };
}

function withSiteLinks(pages: RenderedPage[], files: string[]): RenderedPage[] {
    const map = linkMapOf(pages, files);
    const problems: string[] = [];
    const rewritten = pages.map(({ page, rendered }) => {
        const result = rewriteLinks(rendered.html, page.path, map);
        problems.push(...result.problems);
        return { page, rendered: { ...rendered, html: result.html } };
    });
    if (problems.length > 0) throw new Error(`Broken links in the docs:\n  ${problems.join("\n  ")}`);
    return rewritten;
}

class Renderer {
    readonly #renderMarkdown: LoaderContext["renderMarkdown"];
    readonly #cache = new Map<string, { body: string; rendered: Rendered }>();

    constructor(renderMarkdown: LoaderContext["renderMarkdown"]) {
        this.#renderMarkdown = renderMarkdown;
    }

    async render({ path, body }: Page): Promise<Rendered> {
        const cached = this.#cache.get(path);
        if (cached?.body === body) return cached.rendered;
        const rendered = await this.#renderMarkdown(body, { fileURL: pathToFileURL(join(repoRoot, path)) });
        this.#cache.set(path, { body, rendered });
        return rendered;
    }
}

async function loadPages({ store, parseData, generateDigest }: LoaderContext, renderer: Renderer): Promise<void> {
    const files = repoFiles();
    const dates = lastUpdatedDates();
    const renderedPages: RenderedPage[] = [];
    for (const page of listPages(files)) renderedPages.push({ page, rendered: await renderer.render(page) });
    const pages = withSiteLinks(renderedPages, files);

    const entries = await Promise.all(
        pages.map(async ({ page, rendered }) => ({
            id: page.id,
            data: await parseData({
                id: page.id,
                data: {
                    title: page.title,
                    description: page.description,
                    editUrl: `${repoUrl}/edit/${mainBranch}/${page.path}`,
                    lastUpdated: dates.get(page.path),
                },
            }),
            body: page.body,
            filePath: `../${page.path}`,
            digest: generateDigest(`${page.title}\n${rendered.html}`),
            rendered,
        })),
    );
    store.clear();
    for (const entry of entries) store.set(entry);
}

function reloadOnChanges(context: LoaderContext, renderer: Renderer): void {
    const { watcher, logger } = context;
    if (!watcher) return;
    watcher.add([join(repoRoot, "docs"), ...listPages().map((page) => join(repoRoot, page.path))]);
    let waiting: NodeJS.Timeout | undefined;
    const reload = () =>
        loadPages(context, renderer).then(
            () => logger.info("Reloaded the docs"),
            (error: Error) => logger.error(error.message),
        );
    watcher.on("all", (_event, path) => {
        if (!path.endsWith(".md")) return;
        clearTimeout(waiting);
        waiting = setTimeout(reload, WAIT_FOR_MORE_CHANGES_MS);
    });
}

export function repoDocs(): Loader {
    return {
        name: "repo-docs",
        async load(context) {
            const renderer = new Renderer(context.renderMarkdown);
            await loadPages(context, renderer);
            reloadOnChanges(context, renderer);
        },
    };
}
