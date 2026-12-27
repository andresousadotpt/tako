const LONGEST_DESCRIPTION = 160;
const FENCED_CODE = /^(```|~~~)[\s\S]*?^\1.*$/gm;
const NOT_A_PARAGRAPH = /^(#|\||>|<|[-*+] |\d+\. |\*\*Status:\*\*|\[[^\]]+\]: )/;

export function withoutInlineMarkdown(text: string): string {
    return text
        .replace(/!\[([^\]]*)\]\([^)]*\)/g, "$1")
        .replace(/\[([^\]]*)\](\([^)]*\)|\[[^\]]*\])/g, "$1")
        .replace(/(\*\*|__)(.+?)\1/g, "$2")
        .replace(/(^|\W)[*_]([^*_]+)[*_](?=\W|$)/g, "$1$2")
        .replace(/`([^`]*)`/g, "$1")
        .replace(/\s+/g, " ")
        .trim();
}

function shortened(text: string): string {
    if (text.length <= LONGEST_DESCRIPTION) return text;
    const start = text.slice(0, LONGEST_DESCRIPTION);
    const lastSentence = start.match(/^.*[.?!](?= )/)?.[0];
    return lastSentence ?? `${start.replace(/[\s,;:]*\S*$/, "")}…`;
}

export function firstParagraph(markdown: string): string | undefined {
    const paragraphs = markdown
        .replace(FENCED_CODE, "")
        .split(/\n\s*\n/)
        .map((block) => block.trim())
        .filter((block) => block !== "" && !NOT_A_PARAGRAPH.test(block));
    const chosen = paragraphs.find((block) => !block.endsWith(":")) ?? paragraphs[0];
    return chosen && shortened(withoutInlineMarkdown(chosen));
}
