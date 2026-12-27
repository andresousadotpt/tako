import { readFileSync } from "node:fs";
import { join } from "node:path";
import { repoRoot } from "../repo-docs/repository";

const SCREEN_ITEM = /<li>(\s*)<a href="([^"]+\.png)">/g;
const PNG_WIDTH_OFFSET = 16;
const PNG_HEIGHT_OFFSET = 20;

export function withThumbnails(html: string): string {
    return html.replace(SCREEN_ITEM, (_item, space: string, href: string) => {
        const { width, height } = sizeOf(href);
        const image = `<img src="${href}" alt="" width="${width}" height="${height}" loading="lazy" decoding="async">`;
        return `<li class="screen">${space}<a href="${href}">${image}`;
    });
}

function sizeOf(href: string): { width: number; height: number } {
    const path = decodeURI(href.slice(import.meta.env.BASE_URL.length));
    const png = readFileSync(join(repoRoot, path));
    return { width: png.readUInt32BE(PNG_WIDTH_OFFSET), height: png.readUInt32BE(PNG_HEIGHT_OFFSET) };
}
