import type { StarlightUserConfig } from "@astrojs/starlight/types";
import { type ContentsGroup, type ContentsRow, type FolderEntry, readContents } from "./repo-docs/contents.ts";
import { shortLabel } from "./repo-docs/labels.ts";
import type { Page } from "./repo-docs/pages.ts";

type SidebarItem = NonNullable<StarlightUserConfig["sidebar"]>[number];

const DECISIONS_GROUP = "Decisions";
const allDecisions: SidebarItem = { label: "All decisions", link: "/decisions/" };

const STATUS_BADGES = {
    Draft: "note",
    Proposed: "caution",
    Replaced: "default",
} as const;

function badgeOf(page: Page) {
    const status = page.status?.name.split(" ")[0];
    if (!status || status === "Accepted") return undefined;
    return { text: status, variant: STATUS_BADGES[status as keyof typeof STATUS_BADGES] ?? "default" };
}

function linkTo(page: Page, label: string): SidebarItem {
    return { slug: page.id, label, badge: badgeOf(page) };
}

function folderItems(readme: Page, entries: FolderEntry[]): SidebarItem[] {
    return [
        linkTo(readme, "Overview"),
        ...entries.map(({ page, folder }) => linkOrFolder(page, shortLabel(page), folder)),
    ];
}

function linkOrFolder(page: Page, label: string, folder: FolderEntry[]): SidebarItem {
    if (folder.length === 0) return linkTo(page, label);
    return { label, collapsed: true, items: folderItems(page, folder) };
}

function rowItems(rows: ContentsRow[]): SidebarItem[] {
    const [onlyRow] = rows;
    if (rows.length === 1 && onlyRow.folder.length > 0) return folderItems(onlyRow.page, onlyRow.folder);
    return rows.map(({ page, label, folder }) => linkOrFolder(page, label, folder));
}

function groupItems({ label, rows }: ContentsGroup): SidebarItem[] {
    return label === DECISIONS_GROUP ? [allDecisions, ...rowItems(rows)] : rowItems(rows);
}

export function sidebarFrom(halves = readContents()): SidebarItem[] {
    return [
        { slug: "overview", label: "Overview" },
        ...halves.map(({ label, groups }) => ({
            label,
            items: groups.map((group) => ({ label: group.label, items: groupItems(group) })),
        })),
    ];
}

export const sidebar = sidebarFrom();
