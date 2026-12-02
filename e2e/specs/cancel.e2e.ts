import { existsSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { $, browser, expect } from "@wdio/globals";
import { Key } from "webdriverio";
import type { ModeConfig } from "../../src/lib/stores/schema/cmd-config-schema.ts";
import { fixture, isRunning, switchCommand, useConfig, waitForCommand, waitForLines, waitForRows } from "../helpers.ts";

const list: ModeConfig = { mode: "list", displayOptions: {}, activationOptions: { activateAction: "copy" } };

/**
 * Puts text in the input in one go, as pasting does, so there's one run. Then, if given, presses
 * a key, in the same go. A run starts 30 ms after the last change to the input. Through the
 * driver every key is its own request, which can take longer than that, so doing both inside the
 * page is the only way to be sure the key comes first.
 */
async function typeInOneGo(text: string, key = "", withCmdOrCtrl = false) {
    const mac = process.platform === "darwin";
    await browser.execute((text, key, meta, ctrl) => {
        const input = document.getElementById("cmdInput");
        if (!(input instanceof HTMLInputElement)) throw new Error("There's no input");
        input.value = text;
        input.dispatchEvent(new Event("input", { bubbles: true }));
        if (key) input.dispatchEvent(new KeyboardEvent("keydown", { key, metaKey: meta, ctrlKey: ctrl, bubbles: true }));
    }, text, key, withCmdOrCtrl && mac, withCmdOrCtrl && !mac);
}

describe("stopping and replacing runs", () => {
    const folder = mkdtempSync(path.join(tmpdir(), "dynio-e2e-cancel-"));
    // Each command adds the queries it was run with to its own file
    const marks = path.join(folder, "marks");
    const otherMarks = path.join(folder, "other-marks");
    // The slow command adds its process ID
    const pids = path.join(folder, "pids");

    before(async () => {
        await useConfig({
            mark: { command: fixture("mark"), arguments: [marks], placeholderText: "mark", hotkeyNumber: 1, modeConfig: list },
            other: { command: fixture("mark"), arguments: [otherMarks], placeholderText: "other", hotkeyNumber: 2, modeConfig: list },
            slow: { command: fixture("slow-result"), arguments: [pids], placeholderText: "slow", hotkeyNumber: 3, modeConfig: list },
        });
    });

    beforeEach(() => {
        for (const file of [marks, otherMarks, pids]) rmSync(file, { force: true });
    });

    // Shows the other tests would see a run if there was one
    it("a query that's typed and left runs", async () => {
        await typeInOneGo("left");

        expect(await waitForLines(marks, 1)).toEqual(["left"]);
        await browser.keys(Key.Escape);
    });

    it("Esc straight after typing clears the input and runs nothing", async () => {
        await typeInOneGo("never run", "Escape");
        await browser.pause(500);

        expect(existsSync(marks)).toBe(false);
        expect(await $("#cmdInput").getValue()).toBe("");
    });

    it("switching commands straight after typing runs neither command", async () => {
        await typeInOneGo("never run", "2", true);
        await waitForCommand("other");
        await browser.pause(500);

        expect(existsSync(marks)).toBe(false);
        expect(existsSync(otherMarks)).toBe(false);
    });

    it("typing on replaces the run: only the last query's results show, and earlier runs are stopped", async () => {
        await switchCommand(3, "slow");
        const input = $("#cmdInput");
        // Each letter waits for its run to start, so there are three
        for (const [i, letter] of ["a", "b", "c"].entries()) {
            await input.addValue(letter);
            await waitForLines(pids, i + 1);
        }

        await waitForRows(["result: abc"]);
        const [first, second, last] = (await waitForLines(pids, 3)).map(Number);
        await browser.waitUntil(() => !isRunning(first) && !isRunning(second), {
            timeoutMsg: "a replaced run is still going",
        });
        expect(isRunning(last)).toBe(true);

        // Esc clears the input, which stops the last run too
        await browser.keys(Key.Escape);
        await browser.waitUntil(() => !isRunning(last), { timeoutMsg: "Esc didn't stop the run" });
    });
});
