export interface Letter {
    name: string;
    href: string;
}

export interface Glossary {
    html: string;
    letters: Letter[];
}

const TERM_ROW = /<tr>(\s*)<td>(\s*)<strong>([\s\S]*?)<\/strong>/g;

export function linkTerms(html: string): Glossary {
    const firstOfLetter = new Map<string, string>();
    const usedIds = new Set<string>();
    const linked = html.replace(TERM_ROW, (_row, beforeCell: string, beforeTerm: string, term: string) => {
        const id = unusedId(idOf(term), usedIds);
        const letter = id.charAt(0).toUpperCase();
        if (!firstOfLetter.has(letter)) firstOfLetter.set(letter, `#${id}`);
        return `<tr id="${id}">${beforeCell}<td>${beforeTerm}<strong><a href="#${id}">${term}</a></strong>`;
    });
    const letters = [...firstOfLetter].map(([name, href]) => ({ name, href }));
    return { html: linked, letters };
}

function idOf(term: string): string {
    return term
        .replace(/<[^>]+>|&[^;]+;/g, "")
        .toLowerCase()
        .replace(/[^a-z0-9]+/g, "-")
        .replace(/^-+|-+$/g, "");
}

function unusedId(id: string, usedIds: Set<string>): string {
    let candidate = id;
    for (let copy = 1; usedIds.has(candidate); copy++) candidate = `${id}-${copy}`;
    usedIds.add(candidate);
    return candidate;
}
