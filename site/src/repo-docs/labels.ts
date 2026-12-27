import { fileName, type Page } from "./pages.ts";

const LONGEST_LABEL = 42;

function wordsOf(file: string): string {
    const words = file.replace(/^\d{4}-/, "").replace(/\.md$/, "").replaceAll("-", " ");
    return words.charAt(0).toUpperCase() + words.slice(1);
}

export function shortLabel(page: Page): string {
    const number = page.title.match(/^\d{4} /)?.[0] ?? "";
    const name = page.title.slice(number.length).split(": ")[0];
    return number + (name.length > LONGEST_LABEL ? wordsOf(fileName(page)) : name);
}
