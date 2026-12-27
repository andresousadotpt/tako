import { git } from "./repository.ts";

const COMMIT_TIME = /^@(\d+)$/;

export function newestDates(log: string): Map<string, Date> {
    const dates = new Map<string, Date>();
    let time = new Date(0);
    for (const line of log.split("\n")) {
        const seconds = line.match(COMMIT_TIME)?.[1];
        if (seconds) time = new Date(Number(seconds) * 1000);
        else if (line !== "" && !dates.has(line)) dates.set(line, time);
    }
    return dates;
}

export function lastUpdatedDates(): Map<string, Date> {
    const historyIsCut = git("rev-parse", "--is-shallow-repository").trim() === "true";
    if (historyIsCut) return new Map();
    return newestDates(git("log", "--format=@%ct", "--name-only", "--no-renames", "--", "*.md"));
}
