export interface LinkedRow {
    label: string;
    target: string;
    cells: string[];
}

const TABLE_ROW = /^\|(.+)\|\s*$/;
const LINK_IN_THE_FIRST_CELL = /^\s*\[([^\]]*)\]\(([^)#\s]+)[^)]*\)\s*$/;

export function linkedRows(markdown: string): LinkedRow[] {
    return markdown.split("\n").flatMap((line) => {
        const cells = line.match(TABLE_ROW)?.[1].split(/(?<!\\)\|/) ?? [];
        const link = cells[0]?.match(LINK_IN_THE_FIRST_CELL);
        return link ? [{ label: link[1], target: link[2], cells: cells.map((cell) => cell.trim()) }] : [];
    });
}
