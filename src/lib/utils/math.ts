import katex from "katex";
import type { TokenizerAndRendererExtension, Tokens } from "marked";

/*
 * Renders the math in LLM replies with KaTeX. Models write it in several ways:
 * - \( … \) inline and \[ … \] display (GPT's usual)
 * - $ … $ inline and $$ … $$ display
 * - a bare \begin{equation} … \end{equation} block (and align, alignat, gather, CD, and the
 *   starred forms), as KaTeX's own auto-render accepts
 *
 * Math only counts once its closing delimiter is there, so a formula still streaming in stays
 * text until it's complete. Code spans and fenced code are tokenized by marked first, so math
 * inside code is left alone.
 */

const environment = String.raw`\\begin\{(equation\*?|align\*?|alignat\*?|gather\*?|CD)\}[\s\S]+?\\end\{\2\}`;

/** Math within a line or paragraph, each with whether it's display math. Group 1 is the TeX. */
const inlineRules: [RegExp, boolean][] = [
    [/^\$\$((?:\\[\s\S]|[^\\$])+)\$\$/, true],
    [/^\\\[([\s\S]+?)\\\]/, true],
    [/^\\\(([\s\S]+?)\\\)/, false],
    // A bare environment is passed to KaTeX whole, \begin and \end included
    [new RegExp(`^(${environment})`), true],
    // Pandoc's rule, which keeps prices like "$5 and $10" as text: the opening $ is followed by
    // a non-space, the closing $ follows a non-space and isn't followed by a digit
    [/^\$(?!\s)((?:\\.|[^\\$\n])+)(?<!\s)\$(?!\d)/, false],
];

/**
 * Display math with its delimiters on their own lines (up to 3 spaces in). Matching these as
 * blocks keeps lines inside the formula that look like markdown (a "- " list marker, say) from
 * being read as markdown. Group 1 is the TeX.
 */
const blockRules: RegExp[] = [
    /^ {0,3}\$\$[ \t]*\n([\s\S]+?)\n {0,3}\$\$[ \t]*(?:\n+|$)/,
    /^ {0,3}\\\[[ \t]*\n([\s\S]+?)\n {0,3}\\\][ \t]*(?:\n+|$)/,
    new RegExp(`^ {0,3}(${environment})[ \\t]*(?:\\n+|$)`),
];

const cache = new Map<string, string>();

/** KaTeX's HTML for the TeX. The whole reply is re-rendered on every streamed update, hence the cache. */
function render(tex: string, displayMode: boolean): string {
    const key = `${displayMode}:${tex}`;
    let html = cache.get(key);
    if (html === undefined) {
        if (cache.size > 1000) cache.clear();
        // "html" leaves out KaTeX's hidden MathML copy, whose <semantics> and <annotation>
        // DOMPurify strips. Bad TeX shows as red source instead of throwing.
        html = katex.renderToString(tex, { displayMode, throwOnError: false, strict: "ignore", output: "html" });
        cache.set(key, html);
    }
    return html;
}

function firstMatch(src: string, rules: RegExp[]): RegExpExecArray | null {
    for (const rule of rules) {
        const match = rule.exec(src);
        if (match) return match;
    }
    return null;
}

const inlineMath: TokenizerAndRendererExtension = {
    name: "inlineMath",
    level: "inline",
    // Where math could start, so marked's text tokenizer stops there ($ isn't one of its own stops)
    start(src) {
        const index = src.search(/\$|\\[([]|\\begin\{/);
        return index === -1 ? undefined : index;
    },
    tokenizer(src): Tokens.Generic | undefined {
        for (const [rule, displayMode] of inlineRules) {
            const match = rule.exec(src);
            if (match) return { type: "inlineMath", raw: match[0], text: match[1].trim(), displayMode };
        }
    },
    renderer: token => render(String(token.text), token.displayMode === true),
};

const blockMath: TokenizerAndRendererExtension = {
    name: "blockMath",
    level: "block",
    // A line where a math block starts, so a paragraph right above it (no blank line between,
    // as GPT writes it) ends there instead of swallowing the formula
    start(src) {
        for (const found of src.matchAll(/\n(?= {0,3}(?:\$\$|\\\[|\\begin\{))/g)) {
            const index = found.index + 1;
            if (firstMatch(src.slice(index), blockRules)) return index;
        }
    },
    tokenizer(src): Tokens.Generic | undefined {
        const match = firstMatch(src, blockRules);
        if (match) return { type: "blockMath", raw: match[0], text: match[1].trim(), displayMode: true };
    },
    renderer: token => `${render(String(token.text), true)}\n`,
};

export const mathExtensions = [blockMath, inlineMath];
