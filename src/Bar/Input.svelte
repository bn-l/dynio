

<div class="flex items-center gap-3">
    <div
        id="leftDecoration"
        class="flex items-center"
        aria-hidden="true"
    >
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
            <path d="M9 5.5 15.5 12 9 18.5" />
        </svg>
    </div>
    <input
        id="cmdInput"
        class="flex-1 min-w-0 h-full"
        style={fontSizeString}
        placeholder={$currentCmdConfig?.placeholderText}
        autoComplete="off"
        spellCheck="false"
        use:inputFocusAction
        bind:this={inputEl}
        bind:value={$query}
        on:input={() => {
            if(!$currentCmdConfig?.runOnEnter) {
                requestRun($query);
            }
        }}
        on:keydown={(event) => {
            // Only plain Enter runs: Cmd/Ctrl+Enter activates the output (the displays handle it)
            if(
                $currentCmdConfig?.runOnEnter
                && event.key === "Enter"
                && !event.metaKey
                && !event.ctrlKey
            ) {
                requestRun($query);
            }
        }}
    />
</div>

<script lang="ts">
    import { onMount } from "svelte";
    import { currentCmdConfig } from "$lib/stores/cmd-config.js";
    import { query, fileHovering } from "$lib/stores/globals.js";
    import { requestRun } from "$lib/stores/run.ts";
    import { settings } from "$lib/stores/settings.ts";
    import { getCurrentWebview } from "@tauri-apps/api/webview";
    import { inputFocusAction } from "./InputFocusAction.ts";

    let inputEl: HTMLInputElement;

    $: fontSizeString = "font-size: " + ($settings.inputFontSize ?? 1.5.toString()) + "rem";

    /**
     * Puts the path of a file dropped on the window into the input at the caret (replacing any
     * selected text), the way a terminal does. No quoting is needed: the whole input reaches the
     * command as one argument. Setting the value from code doesn't fire `on:input`, so commands
     * that run as you type are run here.
     */
    function insertDroppedPath(path: string) {
        const end = inputEl.value.length;
        inputEl.setRangeText(path, inputEl.selectionStart ?? end, inputEl.selectionEnd ?? end, "end");
        $query = inputEl.value;
        // Focusing scrolls a long path so the caret shows. The input usually has focus already,
        // and focusing it again does nothing, so it's blurred first.
        inputEl.blur();
        inputEl.focus();
        if (!$currentCmdConfig?.runOnEnter) requestRun($query);
    }

    // Only the first dropped file is used, since the input is a single argument.
    onMount(() => {
        const unlisten = getCurrentWebview().onDragDropEvent(({ payload }) => {
            switch (payload.type) {
                case "enter":
                    $fileHovering = payload.paths.length > 0;
                    break;
                case "drop":
                    $fileHovering = false;
                    if (payload.paths[0]) insertDroppedPath(payload.paths[0]);
                    break;
                case "leave":
                    $fileHovering = false;
                    break;
            }
        });
        // Cancel a run that's still waiting on the debounce, so it can't fire after unmount
        return () => { requestRun.cancel(); void unlisten.then(f => f()); };
    });
</script>