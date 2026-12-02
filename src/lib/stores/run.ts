import { get } from "svelte/store";
import { Channel, invoke } from "@tauri-apps/api/core";
import { debounce } from "lodash-es";
import { currentCmdConfig } from "$lib/stores/cmd-config.ts";
import type { CmdConfigItem } from "$lib/stores/schema/cmd-config-schema.ts";
import { errors } from "$lib/stores/errors.ts";
import { currentTrayView, exitCode, query, running, stderr, stdout, stdoutLock, trayOpen } from "$lib/stores/globals.ts";

/** What a running command sends on its run's channel (`RunEvent` in the backend's main.rs) */
export type RunEvent =
    | { event: "stdout"; data: string[] }
    | { event: "stderr"; data: string[] }
    | { event: "error"; data: string }
    | { event: "exit"; data: number | null };

// The channel of the run that's going. Messages, timers and replies that belong to any other
// channel are from a run that was replaced or stopped, and change nothing.
let activeRun: Channel<RunEvent> | undefined;
let clearTimer: ReturnType<typeof setTimeout> | undefined;
let emptyUpdates = 0;

/**
 * Runs the current command with the input as its last argument. Empty input stops the command
 * and clears the output instead, unless the command has `runOnEmptyInput`.
 */
export function startRun(input: string) {
    const config = get(currentCmdConfig);
    if (!config) return;

    if (!input.trim() && !config.runOnEmptyInput) {
        stopRun();
        clearOutput();
        return;
    }

    const stderrFilter = compileStderrFilter(config);
    const run = new Channel<RunEvent>();
    run.onmessage = (message) => {
        if (run !== activeRun) return;
        // A handler that throws would hold up every later message on the channel
        try {
            show(run, message, stderrFilter);
        }
        catch (err) {
            errors.addError(`Couldn't show the command's output: ${String(err)}`, "js");
        }
    };
    activeRun = run;
    running.set(true);
    stdoutLock.set(false);

    invoke("run_program", {
        program: config.command,
        currentDir: config.currentDir,
        arguments: [...(config.arguments ?? [])],
        input,
        streaming: config.modeConfig.mode === "llm",
        onEvent: run,
    })
        .then(() => {
            if (run === activeRun) currentTrayView.set("stdout");
        })
        .catch((err: unknown) => {
            if (err instanceof Error) errors.addError(err.message + err.stack, "unknown");
            else if (typeof err === "string") errors.addError(err, "tauri");
            else errors.addError(JSON.stringify(err), "unknown");
        });
}

/** The command's `stderrFilterRegex`, or nothing (and one error) if it isn't a valid regex */
function compileStderrFilter(config: CmdConfigItem): RegExp | undefined {
    const pattern = config.modeConfig.displayOptions?.stderrFilterRegex;
    if (!pattern) return undefined;
    try {
        return new RegExp(pattern);
    }
    catch (err) {
        errors.addError(`stderrFilterRegex "${pattern}" isn't a valid regex, so stderr isn't filtered: ${String(err)}`, "js");
        return undefined;
    }
}

function show(run: Channel<RunEvent>, message: RunEvent, stderrFilter: RegExp | undefined) {
    switch (message.event) {
        case "stdout":
            showStdout(run, message.data);
            break;
        case "stderr":
            showStderr(message.data, stderrFilter);
            break;
        case "error":
            errors.addError(message.data, "tauri");
            running.set(false);
            break;
        // Exit is always the last message, after all the output
        case "exit":
            running.set(false);
            break;
    }
}

/**
 * Every update is all the output so far. A run starts with an empty one. When output empties,
 * the old output stays up for `noOutputTimeoutMs` so it doesn't flash while typing, unless
 * there have been more than three empty updates in a row.
 */
function showStdout(run: Channel<RunEvent>, lines: string[]) {
    trayOpen.set(true);
    clearTimeout(clearTimer);
    if (lines.length === 0) {
        emptyUpdates += 1;
        if (emptyUpdates > 3) {
            emptyUpdates = 0;
            stdout.set([]);
            return;
        }
        clearTimer = setTimeout(() => {
            if (run === activeRun) stdout.set([]);
        }, get(currentCmdConfig)?.noOutputTimeoutMs ?? 800);
        return;
    }
    emptyUpdates = 0;
    stdout.set(get(currentCmdConfig)?.modeConfig?.displayOptions?.reverse ? [...lines].reverse() : lines);
}

function showStderr(lines: string[], stderrFilter: RegExp | undefined) {
    const text = (stderrFilter ? lines.filter(line => !stderrFilter.test(line)) : lines).join("\n").trim();
    stderr.set(text);
    if (text.length > 0) trayOpen.set(true);
}

/**
 * Runs the command 30 ms after the last call, so typing doesn't start a run for every key.
 * `stopRun` cancels a run that's still waiting.
 */
export const requestRun = debounce(startRun, 30);

/** Stops the command, including a run that's still waiting on `requestRun`'s delay */
export function stopRun() {
    requestRun.cancel();
    activeRun = undefined;
    clearTimeout(clearTimer);
    emptyUpdates = 0;
    void invoke("stop_running");
}

function clearOutput() {
    stdoutLock.set(true);
    exitCode.set(undefined);
    running.set(false);
    stdout.set([]);
    stderr.set("");
}

/** Stops the command and empties the input and the output (Esc, switching commands) */
export function clearInput() {
    stopRun();
    query.set("");
    clearOutput();
}
