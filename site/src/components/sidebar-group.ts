import type { StarlightRouteData } from "@astrojs/starlight/route-data";

type SidebarEntry = StarlightRouteData["sidebar"][number];

export function groupOfLink(sidebar: SidebarEntry[], href: string): string | undefined {
    for (const half of sidebar) {
        if (half.type !== "group") continue;
        const group = half.entries.find((entry) => contains(entry, href));
        if (group) return group.type === "group" ? group.label : half.label;
    }
    return undefined;
}

function contains(entry: SidebarEntry, href: string): boolean {
    if (entry.type === "link") return entry.href === href;
    return entry.entries.some((child) => contains(child, href));
}
