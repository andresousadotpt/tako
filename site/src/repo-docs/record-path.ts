const RECORD = /^docs\/(adrs|rfcs|tdds)\/\d{4}-[^/]+\.md$/;

export function isRecord(path: string): boolean {
    return RECORD.test(path);
}
