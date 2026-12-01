<DisplayWrapper padding="pl-4 py-4 pr-2">
    <div
        id="singleDisplay"
        style={`font-size: ${fontSize}rem`}
    >
        <div class="m-1 mb-2 hyphens-auto">
            {#if parseAnsiColors}
                {@html processedOutput}
            {:else}
                {processedOutput}
            {/if}
        </div>
    </div>
</DisplayWrapper>


<script lang="ts">
    import "./singleDisplay.css";
    import { onDestroy } from "svelte";
    import { hotkeys } from "$lib/actions/hotkeys.ts";
    import { currentCmdConfig } from "$lib/stores/cmd-config.ts";
    import { stdout, statusBar, keySymbols, clearStatusBarIfShowing } from "$lib/stores/globals.ts";
    import type { StatusBarAction, StatusBarState } from "$lib/stores/globals.ts";
    import stripAnsi from 'strip-ansi';
    import { activate } from "$lib/utils/activator.ts";
    import { processSingleOutput } from "./processSingleOuput.ts";
    import DisplayWrapper from "$lib/utils/DisplayWrapper.svelte";

    $: modeConfig = $currentCmdConfig?.modeConfig;
    $: displayOptions = modeConfig?.mode === "single" ? modeConfig.displayOptions : undefined;
    $: parseAnsiColors = modeConfig?.displayOptions?.parseAnsiColors;
    $: activationOptions = modeConfig?.mode === "single" ? modeConfig.activationOptions : undefined;
    $: runOnEnter = $currentCmdConfig?.runOnEnter;

    // What this display last put in the status bar, so it only clears that when it goes away
    let shownStatus: StatusBarState | undefined;

    $: {
        const actions: StatusBarAction[] = [];
        const label = activationOptions?.label ?? activationOptions?.activateAction ?? "copy";
        const cmd = runOnEnter ? `${keySymbols.cmd}+` : "";

        actions.push({ key: `${cmd}${keySymbols.enter}`, label });

        const secondary = activationOptions?.secondaryAction;
        if (secondary) {
            actions.push({
                key: `${cmd}${keySymbols.shift}+${keySymbols.enter}`,
                label: secondary.label ?? secondary.activateAction ?? "copy",
            });
        }

        if (activationOptions?.isPath) {
            actions.push({ key: `${keySymbols.cmd}+O`, label: "reveal" });
        }

        shownStatus = { actions, count: "" };
        $statusBar = shownStatus;
    }

    onDestroy(() => clearStatusBarIfShowing(shownStatus));

    $: processedOutput = processSingleOutput($stdout, displayOptions);

    $: console.debug(processedOutput);

    $: fontSize = displayOptions?.sizeBreakPoint && 
        stripAnsi($stdout.join()).length < displayOptions?.sizeBreakPoint ? 
            displayOptions?.largeSize : 
            displayOptions?.smallSize;


</script>

<svelte:body
    use:hotkeys={{
        handler() {
            if ($currentCmdConfig?.runOnEnter) return;
            void activate(stripAnsi($stdout.join("\n")), activationOptions);
        },
        keys: ["Enter"],
        enabled: true,
    }}
    use:hotkeys={{
        handler() {
            void activate(stripAnsi($stdout.join("\n")), activationOptions);
        },
        keys: ["Enter"],
        modifiers: ["CmdOrCtrl"],
        enabled: true,
    }}
    use:hotkeys={{
        handler() {
            if ($currentCmdConfig?.runOnEnter) return;
            void activate(stripAnsi($stdout.join("\n")), activationOptions, "secondary");
        },
        keys: ["Enter"],
        modifiers: ["Shift"],
        enabled: true,
    }}
    use:hotkeys={{
        handler() {
            void activate(stripAnsi($stdout.join("\n")), activationOptions, "secondary");
        },
        keys: ["Enter"],
        modifiers: ["CmdOrCtrl", "Shift"],
        enabled: true,
    }}
    use:hotkeys={{
        handler() {
            if (activationOptions?.isPath) {
                void activate(stripAnsi($stdout.join("\n")), activationOptions, "reveal");
            }
        },
        keys: ["o"],
        modifiers: ["CmdOrCtrl"],
        enabled: true,
    }}
/>