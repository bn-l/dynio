import { $, browser, expect } from "@wdio/globals";
import { Key } from "webdriverio";
import type { CmdConfig, ModeConfig } from "../../src/lib/stores/schema/cmd-config-schema.ts";
import { fixture, listRows, switchCommand, useConfig } from "../helpers.ts";

const list: ModeConfig = { mode: "list", displayOptions: {}, activationOptions: { activateAction: "copy" } };
const missingProgram = "/nonexistent/dynio-e2e-missing-program";

const commands: CmdConfig = {
    missing: { command: missingProgram, placeholderText: "missing", hotkeyNumber: 1, modeConfig: list },
    report: { command: fixture("report"), placeholderText: "report", hotkeyNumber: 2, modeConfig: list },
};

/** Opens the error list from the status bar's badge and returns what it shows */
async function errorList(): Promise<string> {
    const badge = $(".err-badge");
    await badge.waitForDisplayed();
    await badge.click();
    return $("#tray").getText();
}

/** Goes back to the output, switches to the report command and checks it runs */
async function reportStillRuns() {
    await browser.keys(Key.Escape);
    await switchCommand(2, "report");
    await $("#cmdInput").setValue("still runs");
    await browser.waitUntil(async () => (await listRows())[0] === "still runs", {
        timeoutMsg: "the report command didn't run",
    });
}

describe("errors", () => {
    it("a program that doesn't exist shows an error, and the next command still runs", async () => {
        await useConfig(commands);
        await $("#cmdInput").setValue("x");

        expect(await errorList()).toContain(missingProgram);
        await reportStillRuns();
    });

    it("a mistake in the settings shows an error, and commands still run", async () => {
        await useConfig(commands, "darkMode: yes\n");

        expect(await errorList()).toContain("Error parsing general settings");
        await reportStillRuns();
    });
});
