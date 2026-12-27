import { execFileSync } from "node:child_process";
import { existsSync } from "node:fs";
import { dirname, join } from "node:path";
import { dirname as parentFolder } from "node:path/posix";

export const repoUrl = "https://github.com/andresousadotpt/tako";
export const mainBranch = "main";

const MARKER = "GLOSSARY.md";

function folderWithTheGlossary(start: string): string {
    if (existsSync(join(start, MARKER))) return start;
    const parent = dirname(start);
    if (parent === start) throw new Error(`No folder above ${process.cwd()} has a ${MARKER}.`);
    return folderWithTheGlossary(parent);
}

export const repoRoot = folderWithTheGlossary(process.cwd());

export function git(...args: string[]): string {
    return execFileSync("git", args, { cwd: repoRoot, encoding: "utf8", maxBuffer: 64 * 1024 * 1024 });
}

export function repoFiles(): string[] {
    const listed = git("ls-files", "-z", "--cached", "--others", "--exclude-standard").split("\0");
    return [...new Set(listed)].filter((path) => path !== "" && existsSync(join(repoRoot, path))).sort();
}

export function foldersOf(files: Iterable<string>): Set<string> {
    const folders = new Set<string>();
    for (const file of files) {
        let folder = parentFolder(file);
        while (folder !== "." && !folders.has(folder)) {
            folders.add(folder);
            folder = parentFolder(folder);
        }
    }
    return folders;
}
