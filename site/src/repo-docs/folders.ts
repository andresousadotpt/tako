import { dirname, join } from "node:path/posix";
import { isReadme } from "./catalog.ts";
import type { Page } from "./pages.ts";
import { isRecord } from "./record-path.ts";

const INDEX_ENTRY = /^\s*(?:\|\s*|[-*+] |\d+\. )(?:\*\*)?\[[^\]]*\]\(([^)#\s]+)[^)]*\)/;
const ANY_LINK = /\]\(([^)#\s]+)[^)]*\)/g;
export const CONTENTS_FILE = "docs/README.md";

function linksInReadingOrder(readme: Page): string[] {
    const index = readme.body.split("\n").flatMap((line) => line.match(INDEX_ENTRY)?.[1] ?? []);
    const everywhere = [...readme.body.matchAll(ANY_LINK)].map((link) => link[1]);
    return [...index, ...everywhere].map((href) => join(dirname(readme.path), href).replace(/\/$/, ""));
}

export class Folders {
    readonly #readmes: Map<string, Page>;

    constructor(pages: Page[]) {
        const readmes = pages.filter((page) => isReadme(page.path) && page.path !== CONTENTS_FILE);
        this.#readmes = new Map(readmes.map((page) => [dirname(page.path), page]));
    }

    readmeAbove(page: Page): Page | undefined {
        let folder = isReadme(page.path) ? dirname(dirname(page.path)) : dirname(page.path);
        while (folder !== "." && !this.#readmes.has(folder)) folder = dirname(folder);
        return this.#readmes.get(folder);
    }

    inReadingOrder(readme: Page, pages: Page[]): Page[] {
        const links = linksInReadingOrder(readme);
        const positionOf = (page: Page): number => {
            const position = links.findIndex(
                (link) => link === page.path || (isReadme(page.path) && link === dirname(page.path)),
            );
            if (position === -1 && page.path.startsWith("docs/")) throw unlinked(page, readme);
            return position === -1 ? links.length : position;
        };
        const positions = new Map(pages.map((page) => [page, positionOf(page)]));
        return [...pages].sort((a, b) =>
            isRecord(a.path) && isRecord(b.path)
                ? a.path.localeCompare(b.path)
                : positions.get(a)! - positions.get(b)! || a.title.localeCompare(b.title),
        );
    }
}

function unlinked(page: Page, readme: Page): Error {
    return new Error(`${page.path} has no link in ${readme.path}. Add it there, at its place in the reading order.`);
}
