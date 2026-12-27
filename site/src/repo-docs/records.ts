import { join } from "node:path/posix";
import { fileName, folderOf, listPages, type Page } from "./pages.ts";
import { withoutInlineMarkdown } from "./plain-text.ts";
import { isRecord } from "./record-path.ts";
import { urlOf } from "./site-url.ts";
import { linkedRows } from "./tables.ts";

export type RecordKind = "ADR" | "RFC" | "TDD";

export interface DecisionRecord {
    id: string;
    kind: RecordKind;
    number: string;
    title: string;
    status: string;
    date: string;
    summary: string;
    url: string;
}

const KINDS: Record<string, RecordKind> = { "docs/adrs": "ADR", "docs/rfcs": "RFC", "docs/tdds": "TDD" };

function summaryOf(record: Page, pages: Page[]): string {
    const readmePath = join(folderOf(record), "README.md");
    const readme = pages.find((page) => page.path === readmePath);
    const row = linkedRows(readme?.body ?? "").find((candidate) => candidate.target === fileName(record));
    if (!row?.cells[1]) throw new Error(`${record.path} needs a row in the table of ${readmePath}.`);
    return withoutInlineMarkdown(row.cells[1]);
}

export function listRecords(pages: Page[] = listPages()): DecisionRecord[] {
    return pages
        .filter((page) => isRecord(page.path))
        .map((page) => ({
            id: page.id,
            kind: KINDS[folderOf(page)],
            number: fileName(page).slice(0, 4),
            title: page.title.replace(/^\d{4} /, ""),
            status: page.status!.name,
            date: page.status!.date,
            summary: summaryOf(page, pages),
            url: urlOf(page.id),
        }));
}
