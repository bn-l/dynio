
import yaml from 'yaml';
import type { CmdConfig } from '$lib/stores/schema/cmd-config-schema.ts';
import type { GeneralSettings } from '$lib/stores/schema/general-settings-schema.ts';
import { invoke } from '@tauri-apps/api/core';
import { cmdConfig } from "$lib/stores/cmd-config.ts";
import { settings } from "$lib/stores/settings.ts";
import { currentCmd } from "$lib/stores/globals.js";
import { errors } from '$lib/stores/errors.ts';
import cmdConfigZod from "$lib/stores/schema/generated/cmd-config-schema.zod.js";
import generalSettingsZod from "$lib/stores/schema/generated/general-settings-schema.zod.js";


// Cannot use join, homeDir from '@tauri-apps/api/path' because it relies on navigator.
//  see:
// https://discord.com/channels/616186924390023171/1133036068543934635/1133036068543934635
// https://discord.com/channels/616186924390023171/1248635971017248912/1248636041657843722
// Sveltekits SSG doesn't have access to navigator (browser only) but these imports need it
// Fix:
// Get text from backend, remove any writing / updating code in FE.

function errorMessage(err: unknown): string {
    return err instanceof Error ? err.message : String(err);
}

/**
 * Reads the config files, validates them and installs them in the stores. A mistake is reported
 * in the error list and never stops the rest loading: a command config that can't be used
 * leaves no commands, settings that can't be used are replaced by the defaults, and an unknown
 * defaultCommand by the first command.
 */
export async function loadValidateAndInitConfigStores() {

    let files: { cmd_config: string, settings: string } | undefined;
    try {
        files = await invoke<{ cmd_config: string, settings: string }>("get_config_files");
    }
    catch (err) {
        errors.addError(`Couldn't read the config files: ${errorMessage(err)}`, "tauri");
    }

    const loadedCmdConfig = parseCmdConfig(files?.cmd_config ?? "");
    const loadedGeneralSettings = files ? parseGeneralSettings(files.settings) : generalSettingsZod.parse({});

    // Default command. If not set, find one.

    if (loadedGeneralSettings.defaultCommand && !loadedCmdConfig[loadedGeneralSettings.defaultCommand]) {
        errors.addError(`The default command "${loadedGeneralSettings.defaultCommand}" was not found in the command config file. Please check spelling.`, "js");
        loadedGeneralSettings.defaultCommand = undefined;
    }
    if (!loadedGeneralSettings.defaultCommand) {
        const hkOne = Object.keys(loadedCmdConfig).find(key => loadedCmdConfig[key].hotkeyNumber === 1);
        loadedGeneralSettings.defaultCommand = hkOne ?? Object.keys(loadedCmdConfig)[0];
    }

    cmdConfig.set(loadedCmdConfig);
    settings.set(loadedGeneralSettings);

    currentCmd.update((current) => {
        if (!current) {
            return loadedGeneralSettings.defaultCommand;
        }
        return current;
    })

}

/** The command config, with defaults filled in, or no commands (reported) if it can't be used */
function parseCmdConfig(cmdConfigText: string): CmdConfig {
    if (!cmdConfigText) return {};
    try {
        const loadedCmdConfig: CmdConfig = yaml.parse(cmdConfigText);
        Object.values(loadedCmdConfig).forEach(cmdConfigItem => {
            // Ensure modeConfig exists with a default list mode if not specified
            if (!cmdConfigItem.modeConfig) {
                cmdConfigItem.modeConfig = {
                    mode: "list",
                    displayOptions: {},
                    activationOptions: {}
                };
                return;
            }
            // Ensure displayOptions exists
            if (!cmdConfigItem.modeConfig.displayOptions) {
                cmdConfigItem.modeConfig.displayOptions = {};
            }
            // Ensure emptyDisplayOptions exists
            if (!cmdConfigItem.modeConfig.displayOptions.emptyDisplayOptions) {
                cmdConfigItem.modeConfig.displayOptions.emptyDisplayOptions = {};
            }
            // Ensure activationOptions exists for list/single modes
            const modeConfig = cmdConfigItem.modeConfig;
            if (modeConfig.mode === "list" && !modeConfig.activationOptions) {
                modeConfig.activationOptions = {};
            }
            if (modeConfig.mode === "single" && !modeConfig.activationOptions) {
                modeConfig.activationOptions = {};
            }
        })

        // This applies the defaults in the generated zod files
        return cmdConfigZod.parse(loadedCmdConfig);
    } catch (err) {
        errors.addError(`Error parsing command config. Message: ${errorMessage(err)}`, "js");
        return {};
    }
}

/** The general settings, or the defaults (reported) if they can't be used */
function parseGeneralSettings(generalSettingsText: string): GeneralSettings {
    if (!generalSettingsText) return {};
    try {
        // This applies the defaults in the generated zod files
        return generalSettingsZod.parse(yaml.parse(generalSettingsText));
    } catch (err) {
        errors.addError(`Error parsing general settings. Message: ${errorMessage(err)}`, "js");
        return generalSettingsZod.parse({});
    }
}
