import { dirname, join } from "node:path/posix";
import { mainBranch, repoUrl } from "./repository.ts";
import { siteBase, urlOf } from "./site-url.ts";

export interface LinkablePage {
    path: string;
    id: string;
    anchors: Set<string>;
}

export interface LinkMap {
    files: Set<string>;
    folders: Set<string>;
    pages: Map<string, LinkablePage>;
}

export type Resolved = { url: string } | { problem: string };

const HAS_A_SCHEME = /^([a-z][a-z0-9+.-]*:|\/\/)/i;
const LINK_TAG = /(<a\s(?:[^>]*?\s)?href=")([^"]*)(")/g;

export function isDesignPreview(path: string): boolean {
    return path.startsWith("design/previews/") && path.endsWith(".png");
}

function onGitHub(view: "blob" | "tree", path: string, anchor: string): string {
    return encodeURI(`${repoUrl}/${view}/${mainBranch}/${path}`) + anchor;
}

function toPage(page: LinkablePage, anchor: string): Resolved {
    const name = decodeURIComponent(anchor.slice(1));
    if (name !== "" && !page.anchors.has(name)) return { problem: `${page.path} has no heading "${anchor}"` };
    return { url: urlOf(page.id) + anchor };
}

export function resolveLink(href: string, from: string, map: LinkMap): Resolved {
    if (HAS_A_SCHEME.test(href)) return { url: href };
    const [target, name] = href.split("#", 2);
    const anchor = name === undefined ? "" : `#${name}`;
    const path = target === "" ? from : join(dirname(from), decodeURIComponent(target)).replace(/\/$/, "");
    const page = map.pages.get(path) ?? map.pages.get(join(path, "README.md"));
    if (page) return target === "" ? inThePage(page, anchor) : toPage(page, anchor);
    if (map.folders.has(path)) return { url: onGitHub("tree", path, anchor) };
    if (!map.files.has(path)) return { problem: "no such file in the repo" };
    if (isDesignPreview(path)) return { url: encodeURI(`${siteBase}/${path}`) };
    return { url: onGitHub("blob", path, anchor) };
}

function inThePage(page: LinkablePage, anchor: string): Resolved {
    const checked = toPage(page, anchor);
    return "problem" in checked ? checked : { url: anchor };
}

export function rewriteLinks(html: string, from: string, map: LinkMap): { html: string; problems: string[] } {
    const problems: string[] = [];
    const rewritten = html.replace(LINK_TAG, (tag, start: string, escaped: string, end: string) => {
        const href = escaped.replaceAll("&amp;", "&").replaceAll("&#x26;", "&");
        const resolved = resolveLink(href, from, map);
        if ("url" in resolved) return start + resolved.url.replaceAll("&", "&amp;") + end;
        problems.push(`${from}: ${href} (${resolved.problem})`);
        return tag;
    });
    return { html: rewritten, problems };
}
