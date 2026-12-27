import { readFileSync } from "node:fs";
import { basename, dirname, join } from "node:path/posix";
import { placeOf } from "./catalog.ts";
import { firstParagraph, withoutInlineMarkdown } from "./plain-text.ts";
import { isRecord } from "./record-path.ts";
import { repoFiles, repoRoot } from "./repository.ts";

export interface Status {
    name: string;
    date: string;
}

export interface Page {
    id: string;
    path: string;
    title: string;
    description?: string;
    status?: Status;
    body: string;
}

const STATUS_LINE = /^\*\*Status:\*\* (.+?) · (\d{4}-\d{2}-\d{2})/m;

function statusOf(path: string, body: string): Status {
    const line = body.match(STATUS_LINE);
    if (!line) throw new Error(`${path} needs a line like "**Status:** Proposed · 2026-12-27".`);
    return { name: withoutInlineMarkdown(line[1]), date: line[2] };
}

export function parsePage(path: string, markdown: string): Page | undefined {
    const place = placeOf(path);
    if (!place) return undefined;
    const heading = markdown.match(/^\s*# (.+)\n?/);
    if (!heading) throw new Error(`${path} doesn't start with a "# Title" line.`);
    const body = markdown.slice(heading[0].length);
    return {
        id: place.id,
        path,
        title: place.title ?? withoutInlineMarkdown(heading[1]),
        description: firstParagraph(body),
        status: isRecord(path) ? statusOf(path, body) : undefined,
        body,
    };
}

export function listPages(files: string[] = repoFiles()): Page[] {
    return files
        .filter((path) => path.endsWith(".md"))
        .map((path) => parsePage(path, readFileSync(join(repoRoot, path), "utf8")))
        .filter((page) => page !== undefined);
}

export function fileName(page: Page): string {
    return basename(page.path);
}

export function folderOf(page: Page): string {
    return dirname(page.path);
}
