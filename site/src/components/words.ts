export function hasEveryWord(text: string, query: string): boolean {
    const words = query.toLowerCase().split(/\s+/).filter(Boolean);
    return words.every((word) => text.includes(word));
}
