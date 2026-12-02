import { mkdtempSync, realpathSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { $, browser, expect } from "@wdio/globals";
import { Key } from "webdriverio";
import { fixture, useConfig, waitForLines, waitForRows } from "../helpers.ts";

// The programs print `pwd -P`, and macOS temp folders are behind a symlink, so the folders are
// compared by their real paths
function tempFolder(name: string): string {
    return realpathSync(mkdtempSync(path.join(tmpdir(), `dynio-e2e-${name}-`)));
}

describe("a configured command", () => {
    const runFolder = tempFolder("run");
    const actionFolder = tempFolder("action");
    // The action writes the folder it ran in and the text it got here
    const activated = path.join(actionFolder, "activated");

    before(async () => {
        await useConfig({
            report: {
                command: fixture("report"),
                arguments: ["--flag", "two words"],
                currentDir: runFolder,
                placeholderText: "report",
                modeConfig: {
                    mode: "list",
                    displayOptions: { maxLineLength: 160 },
                    activationOptions: {
                        activateAction: "command",
                        commandPath: fixture("record"),
                        commandArguments: [activated],
                        commandCurrentDir: actionFolder,
                        hideOnActivation: false,
                    },
                },
            },
        });
    });

    beforeEach(() => rmSync(activated, { force: true }));

    // Quotes, $, & and * would all be changed by a shell
    const query = `say "hi" to $HOME & *.txt`;

    it("runs in its folder, after its arguments, with the query as typed", async () => {
        await $("#cmdInput").setValue(query);

        await waitForRows([
            query,
            `cwd: ${runFolder}`,
            `args: [--flag] [two words] [${query}]`,
        ]);
    });

    it("Enter runs the action on the selected line, in the action's folder", async () => {
        await browser.keys(Key.Enter);

        expect(await waitForLines(activated, 2)).toEqual([actionFolder, query]);
    });

    describe("with a line too long to show", () => {
        before(async () => {
            await useConfig({
                long: {
                    command: fixture("long-path"),
                    placeholderText: "long",
                    modeConfig: {
                        mode: "list",
                        displayOptions: { maxLineLength: 160 },
                        activationOptions: {
                            activateAction: "command",
                            commandPath: fixture("record"),
                            commandArguments: [activated],
                            commandCurrentDir: actionFolder,
                            hideOnActivation: false,
                        },
                    },
                },
            });
        });

        it("cuts it short on screen, but the action gets all of it", async () => {
            const longPath = `/${"a-folder-with-a-long-name/".repeat(12)}x`;
            expect(longPath.length).toBeGreaterThan(300);

            // One character, so there's one run
            await $("#cmdInput").setValue("x");
            await waitForRows([longPath.slice(0, 160)]);

            await browser.keys(Key.Enter);

            expect(await waitForLines(activated, 2)).toEqual([actionFolder, longPath]);
        });
    });
});
