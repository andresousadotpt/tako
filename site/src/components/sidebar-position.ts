export function showCurrentPage(): void {
    const pane = document.querySelector<HTMLElement>("#starlight__sidebar");
    const link = pane?.querySelector<HTMLElement>('[aria-current="page"]');
    if (!pane || !link) return;
    const frame = pane.getBoundingClientRect();
    const { top, bottom, height } = link.getBoundingClientRect();
    if (height === 0 || (top >= frame.top && bottom <= frame.bottom)) return;
    pane.scrollTop += top - frame.top - frame.height / 3;
}
