import { $, $$, browser, expect } from "@wdio/globals";
import { fixture, useConfig } from "../helpers.ts";

describe("an LLM reply", () => {
    before(async () => {
        await useConfig({
            ask: { command: fixture("llm-reply"), placeholderText: "ask", modeConfig: { mode: "llm", displayOptions: {} } },
        });
    });

    it("is shown whole, with its math rendered, its table and its paragraphs", async () => {
        await $("#cmdInput").setValue("q");
        const reply = $("#llmDisplay");
        // The last line of the reply
        await browser.waitUntil(async () => (await reply.getText()).includes("It costs"));

        // \(A = \pi r^2\) and \(r\) inline, and \[ E = mc^2 \] on its own
        expect(await $$("#llmDisplay .katex").length).toBe(3);
        expect(await $$("#llmDisplay .katex-display").length).toBe(1);
        // Its separator row came in pieces, two of them the same
        expect(await $$("#llmDisplay table th").length).toBe(2);
        expect(await $$("#llmDisplay table tbody tr").length).toBe(2);
        // A paragraph of its own: the blank line before it came as two newline pieces
        const paragraphs = await $$("#llmDisplay p").map(p => p.getText());
        // Prices aren't math
        expect(paragraphs).toContain("It costs $5 and $10.");
        const text = await reply.getText();
        expect(text).toContain("The area of a circle is");
        expect(text).not.toContain("\\(");
        expect(text).not.toContain("\\[");
    });
});
