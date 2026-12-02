import { existsSync, readFileSync } from "node:fs";
import path from "node:path";
import { $, $$, browser } from "@wdio/globals";
import { Key } from "webdriverio";
import type { CmdConfig } from "../src/lib/stores/schema/cmd-config-schema.ts";
import { testSettings, writeCommands, writeSettings } from "./config-files.ts";

/** A stand-in program in `e2e/fixtures` */
export function fixture(name: string): string {
    return path.resolve(import.meta.dirname, "fixtures", name);
}

function home(): string {
    const dir = process.env.DYNIO_E2E_HOME;
    if (!dir) throw new Error("DYNIO_E2E_HOME isn't set. Run the tests with `npm run test:e2e`.");
    return dir;
}

/**
 * Gives the app these commands and settings, then reloads its page so it reads them, as it does
 * when it starts. Waits until the first command is the current one, which is how it can tell the
 * config has loaded, so that command needs a `placeholderText`.
 */
export async function useConfig(commands: CmdConfig, settings = testSettings) {
    const placeholder = Object.values(commands)[0]?.placeholderText;
    if (!placeholder) throw new Error("Give the first command a placeholderText");
    writeSettings(home(), settings);
    writeCommands(home(), commands);
    await browser.refresh();
    await waitForCommand(placeholder);
}

/** Waits until the command with this `placeholderText` is the current one */
export async function waitForCommand(placeholder: string) {
    await browser.waitUntil(
        async () => (await $("#cmdInput").getAttribute("placeholder")) === placeholder,
        { timeoutMsg: `the command "${placeholder}" never became the current one` },
    );
}

/** Switches commands with its hotkey (Cmd+number on macOS, Ctrl+number elsewhere) */
export async function switchCommand(hotkeyNumber: number, placeholder: string) {
    const modifier = process.platform === "darwin" ? Key.Command : Key.Control;
    await browser.keys([modifier, String(hotkeyNumber)]);
    await waitForCommand(placeholder);
}

/** The text of each row of the list, as shown */
export async function listRows(): Promise<string[]> {
    return $$("#listDisplay .row-text").map(row => row.getText());
}

/** Waits until the list shows exactly these rows */
export async function waitForRows(rows: string[]) {
    let shown: string[] = [];
    try {
        await browser.waitUntil(async () => {
            shown = await listRows();
            return JSON.stringify(shown) === JSON.stringify(rows);
        });
    }
    catch (error) {
        throw new Error(`The list never showed ${JSON.stringify(rows)}. It showed ${JSON.stringify(shown)}. ${String(error)}`);
    }
}

/** The complete lines in a file (none if it doesn't exist) */
export function linesIn(file: string): string[] {
    if (!existsSync(file)) return [];
    const text = readFileSync(file, "utf8");
    const end = text.lastIndexOf("\n");
    return end < 0 ? [] : text.slice(0, end).split("\n");
}

/** Waits until a file a program writes has this many complete lines, and returns them */
export async function waitForLines(file: string, count: number): Promise<string[]> {
    try {
        await browser.waitUntil(() => linesIn(file).length >= count);
    }
    catch (error) {
        throw new Error(`${file} never had ${count} lines. It has ${JSON.stringify(linesIn(file))}. ${String(error)}`);
    }
    return linesIn(file);
}

/** Whether a process is running. Signal 0 only checks that the process exists. */
export function isRunning(pid: number): boolean {
    try {
        process.kill(pid, 0);
        return true;
    }
    catch {
        return false;
    }
}
