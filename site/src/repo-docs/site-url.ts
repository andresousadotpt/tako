export const siteBase = "/tako";

export function urlOf(id: string): string {
    return id === "" ? `${siteBase}/` : `${siteBase}/${id}/`;
}
