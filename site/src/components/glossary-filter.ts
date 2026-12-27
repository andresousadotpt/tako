import { scrollBackTo } from "./scroll";
import { hasEveryWord } from "./words";

interface Term {
    row: HTMLTableRowElement;
    name: string;
    text: string;
}

export function startGlossaryFilter(glossary: HTMLElement): void {
    const filter = glossary.querySelector<HTMLElement>(".glossary-filter")!;
    const input = filter.querySelector("input")!;
    const count = filter.querySelector("output")!;
    const empty = glossary.querySelector<HTMLElement>(".glossary-empty")!;
    const letters = [...glossary.querySelectorAll<HTMLAnchorElement>(".glossary-letters a")];
    const terms = readTerms(glossary);

    function show(query: string): void {
        const shown = terms.filter((term) => {
            const matches = hasEveryWord(term.text, query);
            term.row.hidden = !matches;
            return matches;
        });
        count.value = shown.length === 1 ? "1 term" : `${shown.length} terms`;
        empty.hidden = shown.length > 0;
        updateLetters(letters, shown);
    }

    input.addEventListener("input", () => {
        show(input.value);
        scrollBackTo(glossary);
    });
    input.addEventListener("keydown", (event) => {
        if (event.key !== "Escape") return;
        input.value = "";
        show("");
    });
    window.addEventListener("hashchange", () => {
        const target = document.getElementById(location.hash.slice(1));
        if (!target?.hidden) return;
        input.value = "";
        show("");
        target.scrollIntoView();
    });

    filter.hidden = false;
    show(input.value);
}

function readTerms(glossary: HTMLElement): Term[] {
    return [...glossary.querySelectorAll<HTMLTableRowElement>("tbody tr[id]")].map((row) => ({
        row,
        name: row.id,
        text: row.textContent!.toLowerCase(),
    }));
}

function updateLetters(letters: HTMLAnchorElement[], shown: Term[]): void {
    for (const letter of letters) {
        const first = shown.find((term) => term.name.startsWith(letter.textContent!.toLowerCase()));
        letter.setAttribute("aria-disabled", String(!first));
        letter.tabIndex = first ? 0 : -1;
        if (first) letter.hash = first.name;
    }
}
