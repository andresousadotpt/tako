import { basename, dirname } from "node:path/posix";

interface Source {
    from: string;
    to: string;
    title?: string;
}

export interface Place {
    id: string;
    title?: string;
}

const PUBLISHED: Source[] = [
    { from: "docs/README.md", to: "overview" },
    { from: "GLOSSARY.md", to: "glossary" },
    { from: "docs/", to: "" },
    { from: "design/", to: "design/" },
    { from: "crates/", to: "code/crates/" },
    { from: "scripts/", to: "code/scripts/" },
    { from: "assets/", to: "code/assets/" },
    { from: "spikes/", to: "code/spikes/" },
    { from: "site/", to: "code/site/" },
    { from: "CONTRIBUTING.md", to: "contributing" },
    { from: "AGENTS.md", to: "contributing/rules", title: "Rules" },
    { from: ".github/about.md", to: "contributing/checks", title: "Checks" },
    { from: "SECURITY.md", to: "contributing/security" },
];

const NOT_PUBLISHED = ["README.md", "CLAUDE.md", ".agents/", "crates/testkit/"];

export function isReadme(path: string): boolean {
    return basename(path) === "README.md";
}

function covers(rule: string, path: string): boolean {
    return rule.endsWith("/") ? path.startsWith(rule) : path === rule;
}

function idIn(source: Source, path: string): string {
    if (path === source.from) return source.to;
    const moved = source.to + path.slice(source.from.length);
    return isReadme(moved) ? dirname(moved) : moved.replace(/\.md$/, "");
}

export function placeOf(path: string): Place | undefined {
    if (NOT_PUBLISHED.some((rule) => covers(rule, path))) return undefined;
    const source = PUBLISHED.find((candidate) => covers(candidate.from, path));
    if (!source) {
        throw new Error(
            `${path} isn't on the docs site. Add it to PUBLISHED or NOT_PUBLISHED in site/src/repo-docs/catalog.ts.`,
        );
    }
    return { id: idIn(source, path), title: source.title };
}
