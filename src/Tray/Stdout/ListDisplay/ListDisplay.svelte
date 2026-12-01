
<DisplayWrapper padding="pl-2" keyScroll={false}>
    <div
        id="listDisplay"
        style={displayOptions?.fontSize ? `font-size: ${displayOptions.fontSize}rem` : ""}
    >
        {#each items as item, index (index)}
            <div
                id={`item-${index}`}
                class="list-item {index === selectedIndex ? 'item-selected' : 'item-hover'}"
            >
                <div
                    class="list-item-inner flex items-center gap-3 cursor-pointer"
                    on:click={() => {
                        selectedIndex = index;
                        onActivation?.(item.raw);
                    }}
                    on:contextmenu={(event) => {
                        selectedIndex = index;
                        onActivation?.(item.raw, "reveal");
                        event.preventDefault();
                    }}
                >
                    {#if activationOptions?.isPath}
                        {@const kind = fileKind(iconText(item.raw, extractor, activationOptions.extractorGroup))}
                        <!-- The kind is on the tile too so themes can colour it (main.css) -->
                        <span class="row-icon" data-kind={kind}><FileIcon {kind} /></span>
                    {/if}
                    <!-- pre-line: an item split by a custom lineSplitter can span several lines -->
                    <span class="row-text flex-1 min-w-0 break-all whitespace-pre-line">
                        {#if parseAnsiColors}
                            {@html item.display}
                        {:else}
                            {item.display}
                        {/if}
                    </span>
                    <!-- On every row but only visible on the selected one, so moving the selection
                         never changes how a row's text wraps -->
                    <span class="row-hint" class:row-hint-hidden={index !== selectedIndex} aria-hidden="true">{activateKey}</span>
                </div>
            </div>
        {/each}
    </div>
</DisplayWrapper>

<script lang="ts">
    import { debounce } from "lodash-es";
    import { onDestroy } from "svelte";
    import { hotkeys } from "$lib/actions/hotkeys.ts";
    import { currentCmdConfig } from "$lib/stores/cmd-config.ts";
    import { stdout, statusBar, keySymbols, clearStatusBarIfShowing } from "$lib/stores/globals.ts";
    import type { StatusBarAction, StatusBarState } from "$lib/stores/globals.ts";
    import type { ActivationOptions } from "$lib/stores/schema/cmd-config-schema.ts";
    import { activate, type Activation } from "$lib/utils/activator.ts";
    import { fileKind } from "$lib/utils/fileKind.ts";
    import { processListOutput, type ProcessedItem } from "./processListOutput.ts";
    import DisplayWrapper from "$lib/utils/DisplayWrapper.svelte";
    import FileIcon from "./FileIcon.svelte";

    $: modeConfig = $currentCmdConfig?.modeConfig;
    $: parseAnsiColors = modeConfig?.displayOptions?.parseAnsiColors;
    $: displayOptions = modeConfig?.mode === "list" ? modeConfig.displayOptions : undefined;
    $: activationOptions = modeConfig?.mode === "list" ? modeConfig.activationOptions : undefined;
    $: runOnEnter = $currentCmdConfig?.runOnEnter;
    // Shared by the status bar and the selected row's hint so they can't disagree
    $: activateKey = runOnEnter ? `${keySymbols.cmd}+${keySymbols.enter}` : keySymbols.enter;
    $: secondaryKey = runOnEnter
        ? `${keySymbols.cmd}+${keySymbols.shift}+${keySymbols.enter}`
        : `${keySymbols.shift}+${keySymbols.enter}`;

    // What this list last put in the status bar, so it only clears that when it goes away
    let shownStatus: StatusBarState | undefined;

    $: {
        const actions: StatusBarAction[] = [
            { key: activateKey, label: activationOptions?.label ?? activationOptions?.activateAction ?? "copy" },
        ];

        const secondary = activationOptions?.secondaryAction;
        if (secondary) {
            actions.push({ key: secondaryKey, label: secondary.label ?? secondary.activateAction ?? "copy" });
        }

        if (activationOptions?.isPath) {
            actions.push({ key: `${keySymbols.cmd}+O`, label: "reveal" });
        }

        console.debug("[DEBUG] ListDisplay: SETTING statusBar, actions:", actions.map(a => a.label).join(","), "count:", items.length);
        shownStatus = {
            actions,
            count: !displayOptions?.hideCount && items.length > 0 ? `${items.length} items` : ""
        };
        $statusBar = shownStatus;
    }

    onDestroy(() => {
        console.debug("[DEBUG] ListDisplay: onDestroy - clearing statusBar if it's still the list's");
        clearStatusBarIfShowing(shownStatus);
    });


    // If list doesn't go back to 0 on new output
    // beforeUpdate(() => {
    //     selectedIndex = 0;
    // });

    function onActivation(text: string, which: Activation = "primary") {
        console.debug(`calling activator with: "${text.replace(/<.*?>/gm, '')}"`);
        void activate(text, activationOptions, which);
    }

    // Icons go by the same text Enter and Cmd+O act on: with an extractor regex that's its match,
    // or its extractorGroup group, as in activate(). If the regex doesn't match, or is invalid
    // (activating reports that), the icon goes by the whole line so the list still shows.
    $: extractor = compileExtractor(activationOptions);

    function compileExtractor(options: ActivationOptions | undefined): RegExp | undefined {
        if (!options?.extractorRegexBody) return undefined;
        try {
            return new RegExp(options.extractorRegexBody, options.extractorFlags);
        }
        catch {
            return undefined;
        }
    }

    function iconText(line: string, regex: RegExp | undefined, group: number | undefined): string {
        return (regex && line.match(regex)?.[group ?? 0]) || line;
    }


    let items: ProcessedItem[] = [];
    // NB: Output reversing is done in the stdout listener in App.svelete
    $: items = processListOutput($stdout, {
        maxLineLength: displayOptions?.maxLineLength,
        lineSplitter: displayOptions?.lineSplitter,
        lineSplitterRegex: displayOptions?.lineSplitterRegex,
        parseAnsiColors,
    });
 

    // let items = []; // Items to actually display
    // $: items = processedOutput.slice(0, displayCount); 
    // onMount(() => {
    //     const interval = setInterval(() => {
    //         // Increase displayCount 10% of processedOutput, up to the length of processedOutput
    //         if (displayCount < processedOutput.length) {
    //             displayCount = Math.min(displayCount + processedOutput.length*0.10, processedOutput.length);
    //         }
    //         else {
    //             clearInterval(interval);
    //         }
    //     }, 100);

    //     return () => {
    //         clearInterval(interval);
    //     };
    // });

    let selectedIndex = 0;

    $: {
        if (selectedIndex !== undefined && items.length > 0) {
            const activeItemId = `item-${selectedIndex}`;
            const element = document.getElementById(activeItemId);
            if (element) {
                element.scrollIntoView({
                    behavior: 'instant',
                    block: 'nearest'
                });
            }
        }
    }

    const upDownListHandler = debounce(
        (e: KeyboardEvent, indexChange: number) => {
            e.preventDefault();
            // If we're going back (indexChange < 0), don't go to less than 0.
            //  if we're going forward (indexChange > 0), don't go to more than items.length - 1
            const index =
                indexChange < 0
                    ? Math.max(selectedIndex + indexChange, 0)
                    : Math.min(selectedIndex + indexChange, items.length - 1);

            selectedIndex = index;
        },
        16,
        { leading: true, trailing: false },
    ); 

    // When the tray is not focussed show a "ghost" version of the active highlight


</script>


<svelte:body
    use:hotkeys={{
        handler(event) {
            upDownListHandler(event, -1);
        },
        keys: ["ArrowUp"],
        enabled: true,
    }}
    use:hotkeys={{
        handler(event) {
            upDownListHandler(event, 1);
        },
        keys: ["ArrowDown"],
        enabled: true,
    }}
    use:hotkeys={{
        handler(event) {
            // Prevent up front: the debounce drops repeats, and Ctrl+K would delete the rest of the input line
            event.preventDefault();
            upDownListHandler(event, event.code === "KeyJ" ? 1 : -1);
        },
        codes: ["KeyJ", "KeyK"],
        modifiers: ["CmdOrCtrl"],
        enabled: true,
    }}
    use:hotkeys={{
        handler() {
            console.debug("enter pressed")
            if($currentCmdConfig?.runOnEnter) return;
            onActivation(items[selectedIndex].raw);
        },
        keys: ["Enter"],
        enabled: true,
    }}
    use:hotkeys={{
        handler() {
            console.debug("ctrl + enter pressed")
            onActivation(items[selectedIndex].raw);
        },
        keys: ["Enter"],
        modifiers: ["CmdOrCtrl"],
        enabled: true,
    }}
    use:hotkeys={{
        handler() {
            if($currentCmdConfig?.runOnEnter) return;
            onActivation(items[selectedIndex].raw, "secondary");
        },
        keys: ["Enter"],
        modifiers: ["Shift"],
        enabled: true,
    }}
    use:hotkeys={{
        handler() {
            onActivation(items[selectedIndex].raw, "secondary");
        },
        keys: ["Enter"],
        modifiers: ["CmdOrCtrl", "Shift"],
        enabled: true,
    }}
    use:hotkeys={{
        handler: () => {
            console.debug("opening containing");
            if(activationOptions?.isPath) {
                onActivation(items[selectedIndex].raw, "reveal");
            }
        },
        keys: ["o"],
        modifiers: ["CmdOrCtrl"],
        enabled: true,
    }}

/>