const SCREEN_LINKS = '.sl-markdown-content a[href$=".png"]';

export function startLightbox(dialog: HTMLDialogElement): void {
    const image = dialog.querySelector("img")!;
    const name = dialog.querySelector<HTMLElement>(".lightbox-name")!;
    const position = dialog.querySelector<HTMLElement>(".lightbox-position")!;
    const original = dialog.querySelector<HTMLAnchorElement>(".lightbox-original")!;
    const steps = [...dialog.querySelectorAll<HTMLButtonElement>("[data-step]")];
    const links = [...document.querySelectorAll<HTMLAnchorElement>(SCREEN_LINKS)];
    const screens = [...new Map(links.map((link) => [link.href, link])).values()];
    let current = 0;

    function show(index: number): void {
        current = (index + screens.length) % screens.length;
        const { href } = screens[current];
        const text = nameOf(screens[current]);
        image.src = href;
        image.alt = text;
        name.textContent = text;
        original.href = href;
        position.textContent = `${current + 1} of ${screens.length}`;
    }

    for (const link of links) {
        link.addEventListener("click", (event) => {
            if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
            event.preventDefault();
            show(screens.findIndex((screen) => screen.href === link.href));
            dialog.showModal();
        });
    }

    for (const step of steps) {
        step.hidden = screens.length < 2;
        step.addEventListener("click", () => show(current + Number(step.dataset.step)));
    }

    dialog.addEventListener("keydown", (event) => {
        if (event.key === "ArrowRight") show(current + 1);
        if (event.key === "ArrowLeft") show(current - 1);
    });
    dialog.addEventListener("click", (event) => {
        if (event.target === dialog) dialog.close();
    });
    dialog.addEventListener("close", () => image.removeAttribute("src"));
}

function nameOf(link: HTMLAnchorElement): string {
    const item = link.closest("li.screen");
    const description = item?.textContent?.replace(link.textContent!, "").replace(/^\s*:\s*/, "").trim();
    return description || link.textContent!.trim();
}
