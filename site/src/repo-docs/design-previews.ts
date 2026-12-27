import { createReadStream } from "node:fs";
import { copyFile, mkdir } from "node:fs/promises";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import type { AstroIntegration } from "astro";
import { isDesignPreview } from "./links.ts";
import { repoFiles, repoRoot } from "./repository.ts";

const PREVIEW_URL = /\/(design\/previews\/[^?#]+\.png)(?:[?#]|$)/;

async function copyPreviews(outputFolder: string): Promise<number> {
    const previews = repoFiles().filter(isDesignPreview);
    const folders = new Set(previews.map((path) => dirname(join(outputFolder, path))));
    await Promise.all([...folders].map((folder) => mkdir(folder, { recursive: true })));
    await Promise.all(previews.map((path) => copyFile(join(repoRoot, path), join(outputFolder, path))));
    return previews.length;
}

export function designPreviews(): AstroIntegration {
    return {
        name: "design-previews",
        hooks: {
            "astro:server:setup": ({ server }) => {
                server.middlewares.use((request, response, next) => {
                    const preview = request.url?.match(PREVIEW_URL)?.[1];
                    if (!preview) return next();
                    const path = decodeURIComponent(preview);
                    if (!repoFiles().includes(path)) return next();
                    response.setHeader("Content-Type", "image/png");
                    createReadStream(join(repoRoot, path)).pipe(response);
                });
            },
            "astro:build:done": async ({ dir, logger }) => {
                logger.info(`Copied ${await copyPreviews(fileURLToPath(dir))} design previews`);
            },
        },
    };
}
