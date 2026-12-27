import { join } from "node:path/posix";
import { CONTENTS_FILE, Folders } from "./folders.ts";
import { folderOf, listPages, type Page } from "./pages.ts";
import { firstParagraph, withoutInlineMarkdown } from "./plain-text.ts";
import { urlOf } from "./site-url.ts";
import { type LinkedRow, linkedRows } from "./tables.ts";

export interface ContentsHalf {
    label: string;
    intro?: string;
    groups: ContentsGroup[];
}

export interface ContentsGroup {
    label: string;
    rows: ContentsRow[];
}

export interface ContentsRow {
    label: string;
    whatYouLearn: string;
    url: string;
    page: Page;
    folder: FolderEntry[];
}

export interface FolderEntry {
    page: Page;
    folder: FolderEntry[];
}

interface Section {
    title: string;
    text: string;
}

function sectionsAt(level: "##" | "###", markdown: string): Section[] {
    const [, ...sections] = `\n${markdown}`.split(new RegExp(`\\n${level} `));
    return sections.map((section) => {
        const [title, ...lines] = section.split("\n");
        return { title: withoutInlineMarkdown(title), text: lines.join("\n") };
    });
}

export function readContents(pages: Page[] = listPages()): ContentsHalf[] {
    const pageAt = new Map(pages.map((page) => [page.path, page]));
    const contentsPage = pageAt.get(CONTENTS_FILE);
    if (!contentsPage) throw new Error(`${CONTENTS_FILE} is missing. It holds the reading order of the site.`);
    const folders = new Folders(pages);

    const pageOf = (row: LinkedRow): Page => {
        const path = join(folderOf(contentsPage), row.target);
        const page = pageAt.get(path) ?? pageAt.get(join(path, "README.md"));
        if (!page) throw new Error(`${CONTENTS_FILE} lists ${row.target}, which isn't a page on the docs site.`);
        return page;
    };

    const halfSections = sectionsAt("##", contentsPage.body).filter(({ text }) => sectionsAt("###", text).length > 0);
    const listed = halfSections.flatMap(({ text }) => linkedRows(text).map(pageOf));
    const reached = new Set<Page>([contentsPage]);
    for (const page of listed) {
        if (reached.has(page)) throw new Error(`${CONTENTS_FILE} lists ${page.path} twice.`);
        reached.add(page);
    }

    const childrenOf = Map.groupBy(
        pages.filter((page) => page !== contentsPage),
        (page) => folders.readmeAbove(page),
    );
    for (const [readme, children] of childrenOf) if (readme) folders.inReadingOrder(readme, children);

    const folderEntries = (readme: Page): FolderEntry[] => {
        const children = childrenOf.get(readme) ?? [];
        const isListedPageByPage = children.some((child) => listed.includes(child));
        if (isListedPageByPage) return [];
        return folders.inReadingOrder(readme, children).map((page) => {
            reached.add(page);
            return { page, folder: folderEntries(page) };
        });
    };

    const halves = halfSections.map(({ title, text }) => ({
        label: title,
        intro: firstParagraph(text),
        groups: sectionsAt("###", text).map((group) => ({
            label: group.title,
            rows: linkedRows(group.text).map((row) => {
                const page = pageOf(row);
                return {
                    label: withoutInlineMarkdown(row.label),
                    whatYouLearn: withoutInlineMarkdown(row.cells[1] ?? ""),
                    url: urlOf(page.id),
                    page,
                    folder: folderEntries(page),
                };
            }),
        })),
    }));

    const missing = pages.filter((page) => !reached.has(page)).map((page) => page.path);
    if (missing.length > 0) {
        throw new Error(`Not reached from ${CONTENTS_FILE}: ${missing.join(", ")}. Add a row there.`);
    }
    return halves;
}
