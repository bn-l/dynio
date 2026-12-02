import { get } from "svelte/store";
import { invoke } from "@tauri-apps/api/core";
import { debounce } from "lodash-es";
import { currentCmdConfig } from "$lib/stores/cmd-config.ts";
import { errors } from "$lib/stores/errors.ts";
import { currentTrayView, exitCode, query, running, stderr, stdout, stdoutLock } from "$lib/stores/globals.ts";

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

    running.set(true);
    stdoutLock.set(false);

    invoke("run_program", {
        program: config.command,
        currentDir: config.currentDir,
        arguments: [...(config.arguments ?? [])],
        input,
        streaming: config.modeConfig.mode === "llm",
    })
        .then(() => currentTrayView.set("stdout"))
        .catch((err: unknown) => {
            if (err instanceof Error) errors.addError(err.message + err.stack, "unknown");
            else if (typeof err === "string") errors.addError(err, "tauri");
            else errors.addError(JSON.stringify(err), "unknown");
        });
}

/**
 * Runs the command 30 ms after the last call, so typing doesn't start a run for every key.
 * `stopRun` cancels a run that's still waiting.
 */
export const requestRun = debounce(startRun, 30);

/** Stops the command, including a run that's still waiting on `requestRun`'s delay */
export function stopRun() {
    requestRun.cancel();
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
