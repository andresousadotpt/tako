import { scrollBackTo } from "./scroll";
import { hasEveryWord } from "./words";

export function startDecisionFilter(page: HTMLElement): void {
    const form = page.querySelector<HTMLFormElement>(".decision-filter")!;
    const count = form.querySelector("output")!;
    const empty = page.querySelector<HTMLElement>(".decision-empty")!;
    const sections = [...page.querySelectorAll<HTMLElement>(".decision-section")];

    function show(): void {
        const wanted = new FormData(form);
        const query = String(wanted.get("words"));
        let shown = 0;
        for (const section of sections) {
            const records = [...section.querySelectorAll<HTMLElement>(".decision")];
            for (const record of records) {
                record.hidden = !(
                    isWanted(wanted.get("kind"), record.dataset.kind) &&
                    isWanted(wanted.get("status"), record.dataset.status) &&
                    hasEveryWord(record.textContent!.toLowerCase(), query)
                );
            }
            const shownHere = records.filter((record) => !record.hidden).length;
            section.hidden = shownHere === 0;
            shown += shownHere;
        }
        count.value = shown === 1 ? "1 record" : `${shown} records`;
        empty.hidden = shown > 0;
    }

    form.addEventListener("input", () => {
        show();
        scrollBackTo(page);
    });
    form.addEventListener("submit", (event) => event.preventDefault());
    form.hidden = false;
    show();
}

function isWanted(choice: FormDataEntryValue | null, value: string | undefined): boolean {
    return choice === "" || choice === value;
}
