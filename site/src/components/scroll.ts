export function scrollBackTo(list: HTMLElement): void {
    if (list.getBoundingClientRect().top < 0) list.scrollIntoView();
}
