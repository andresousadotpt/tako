import { defineConfig } from "astro/config";
import starlight from "@astrojs/starlight";
import { designPreviews } from "./src/repo-docs/design-previews.ts";
import { siteBase } from "./src/repo-docs/site-url.ts";
import { sidebar } from "./src/sidebar.ts";

export default defineConfig({
    site: "https://andresousadotpt.github.io",
    base: siteBase,
    vite: { server: { fs: { allow: [".."] } } },
    integrations: [
        starlight({
            title: "tako",
            logo: { src: "../assets/logo/tako.svg", alt: "" },
            favicon: "/favicon.svg",
            customCss: [
                "./src/styles/fonts.css",
                "./src/styles/theme.css",
                "./src/styles/frame.css",
                "./src/styles/reading.css",
                "./src/styles/controls.css",
                "./src/styles/glossary.css",
                "./src/styles/screens.css",
            ],
            components: {
                Hero: "./src/components/Hero.astro",
                MarkdownContent: "./src/components/MarkdownContent.astro",
                Pagination: "./src/components/Pagination.astro",
            },
            expressiveCode: {
                shiki: { langAlias: { "elixir-heex": "html" } },
                themes: ["github-dark-default", "github-light-default"],
                styleOverrides: { borderRadius: "0.625rem", frames: { shadowColor: "transparent" } },
            },
            social: [
                {
                    icon: "github",
                    label: "GitHub",
                    href: "https://github.com/andresousadotpt/tako",
                },
            ],
            sidebar,
        }),
        designPreviews(),
    ],
});
