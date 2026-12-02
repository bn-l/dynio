import { writeFileSync } from "node:fs";
import path from "node:path";
import type { CmdConfig } from "../src/lib/stores/schema/cmd-config-schema.ts";

/** dynio's config folder when `XDG_CONFIG_HOME` is `home` */
export function configDir(home: string): string {
    return path.join(home, "dynio");
}

/**
 * The test app's settings:
 * 1. A global shortcut nobody presses, so it never takes yours (Option+Space) if your dynio isn't
 *    running.
 * 2. The window stays up when another app takes focus, so clicking elsewhere while the tests run
 *    doesn't hide it.
 */
export const testSettings = `globalShortcut: "Control+Option+Shift+F19"
hideOnLostFocus: false
`;

/** Writes the commands file. JSON is valid YAML, so the config is written as JSON. */
export function writeCommands(home: string, commands: CmdConfig) {
    writeFileSync(path.join(configDir(home), "cmd-config.yaml"), JSON.stringify(commands, null, 4));
}

export function writeSettings(home: string, settings: string) {
    writeFileSync(path.join(configDir(home), "general-settings.yaml"), settings);
}
