
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { openPath } from "@tauri-apps/plugin-opener";
import type { ActivationAction, ActivationOptions } from "$lib/stores/schema/cmd-config-schema.ts";
import { errors } from "$lib/stores/errors.ts";
import { invoke } from "@tauri-apps/api/core";

const defaultActivationOptions: ActivationOptions = {
    activateAction: "copy",
    extractorRegexBody: undefined,
    extractorFlags: undefined,
    extractorGroup: undefined,
};

/**
 * Which action to run on the extracted text:
 * - "primary": the command's action (Enter)
 * - "secondary": its secondaryAction (Shift+Enter). Does nothing if it has none.
 * - "reveal": open the folder the path is in (Cmd/Ctrl+O), whatever the actions are
 */
export type Activation = "primary" | "secondary" | "reveal";


export async function activate(
    text: string,
    options: ActivationOptions = defaultActivationOptions,
    which: Activation = "primary"
) {

    console.debug(`in activation function with: '${text}'`);

    const action: ActivationAction | undefined = which === "secondary" ? options.secondaryAction : options;
    if (!action) return;

    const { extractorRegexBody, extractorFlags, extractorGroup } = options;

    // When the extractor finds nothing, nothing is run: the action is meant for the extracted
    // text, and a command (one that deletes its argument, say) mustn't get the whole line
    if (extractorRegexBody) {
        const extractorRegex = new RegExp(extractorRegexBody, extractorFlags)
        const match = text.match(extractorRegex);
        if (!match) {
            errors.addError(`Regex ${extractorRegex} didn't match anything in ${text}`, "js");
            return;
        }
        const extracted = extractorGroup ? match[extractorGroup] : match[0];
        if (!extracted) {
            errors.addError(`Extractor regex ${extractorRegex} failed to extract any text in ${text}`, "js");
            return;
        }
        text = extracted;
    }

    // A text with several paths, one per line, reveals the first one's folder
    if (which === "reveal") text = await invoke("trim_path", { path: text.split("\n")[0] });

    try {
        // Cmd/Ctrl+O opens the folder whatever the action is. It used to do the action with the
        // folder's path, e.g. run the command on the folder.
        if (which === "reveal") {
            await openPath(text);
        }
        else if (action.activateAction === "command") {
            const args = [...(action.commandArguments ?? []), text];
            await invoke("spawn_detached", {
                program: action.commandPath,
                arguments: args,
                currentDir: action.commandCurrentDir,
            });
        }
        else {
            const run = action.activateAction === "open" ? openPath : writeText;
            await run(text);
        }

        if (options.hideOnActivation ?? true) {
            await invoke("hide_main");
        }
    }
    catch(error) {
        const errorMsg = error instanceof Error ? error.message : String(error);
        errors.addError(`Could not perform activateAction '${action.activateAction}'. Received text: "${text}". ${errorMsg}`,
            "tauri");
    }

}
