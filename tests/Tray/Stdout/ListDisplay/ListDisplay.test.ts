/**
 * @vitest-environment jsdom
 */
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, fireEvent, cleanup } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { stdout, statusBar, keySymbols, currentCmd } from '$lib/stores/globals';
import { cmdConfig } from '$lib/stores/cmd-config';
import type { ActivationOptions, CmdConfigItem } from '$lib/stores/schema/cmd-config-schema';
import ListDisplay from '../../../../src/Tray/Stdout/ListDisplay/ListDisplay.svelte';
import { stubPanelScroll } from '../../../helpers/panelScroll';

// Mock Tauri APIs
const mockInvoke = vi.fn();
const mockWriteText = vi.fn();
const mockOpenPath = vi.fn();

vi.mock('@tauri-apps/api/core', () => ({
    invoke: (...args: unknown[]) => mockInvoke(...args),
}));

vi.mock('@tauri-apps/plugin-clipboard-manager', () => ({
    writeText: (...args: unknown[]) => mockWriteText(...args),
}));

vi.mock('@tauri-apps/plugin-opener', () => ({
    openPath: (...args: unknown[]) => mockOpenPath(...args),
}));

// Helper function to create a minimal config
function createConfig(overrides: Partial<CmdConfigItem> = {}): CmdConfigItem {
    return {
        program: 'test',
        modeConfig: {
            mode: 'list',
            displayOptions: {},
            activationOptions: {
                activateAction: 'copy',
            },
        },
        ...overrides,
    };
}

describe('ListDisplay.svelte', () => {
    beforeEach(() => {
        vi.clearAllMocks();
        mockInvoke.mockResolvedValue(undefined);
        mockWriteText.mockResolvedValue(undefined);
        mockOpenPath.mockResolvedValue(undefined);

        // Reset stores
        stdout.set([]);
        statusBar.set({ actions: [], count: '' });
        currentCmd.set('test-cmd');
        cmdConfig.set({
            'test-cmd': createConfig(),
        });

        // Mock console.log to reduce noise
        vi.spyOn(console, 'log').mockImplementation(() => {});

        // Mock scrollIntoView
        Element.prototype.scrollIntoView = vi.fn();
    });

    afterEach(() => {
        cleanup();
        vi.restoreAllMocks();
    });

    describe('rendering items', () => {
        it('renders items from $stdout', () => {
            stdout.set(['item1', 'item2', 'item3']);

            const { container } = render(ListDisplay);

            const items = container.querySelectorAll('.list-item');
            expect(items).toHaveLength(3);
        });

        it('renders empty list when stdout is empty', () => {
            stdout.set([]);

            const { container } = render(ListDisplay);

            const items = container.querySelectorAll('.list-item');
            expect(items).toHaveLength(0);
        });

        it('displays item text content', () => {
            stdout.set(['Hello World']);

            const { container } = render(ListDisplay);

            expect(container.textContent).toContain('Hello World');
        });

        it('applies fontSize from displayOptions', () => {
            cmdConfig.set({
                'test-cmd': createConfig({
                    modeConfig: {
                        mode: 'list',
                        displayOptions: { fontSize: 1.5 },
                        activationOptions: {},
                    },
                }),
            });
            stdout.set(['test']);

            const { container } = render(ListDisplay);

            const listDisplay = container.querySelector('#listDisplay');
            expect(listDisplay?.getAttribute('style')).toContain('font-size: 1.5rem');
        });

        it('does not apply fontSize style when not specified', () => {
            stdout.set(['test']);

            const { container } = render(ListDisplay);

            const listDisplay = container.querySelector('#listDisplay');
            expect(listDisplay?.getAttribute('style')).toBe('');
        });
    });

    describe('parseAnsiColors option', () => {
        it('uses {@html} when parseAnsiColors is true', () => {
            cmdConfig.set({
                'test-cmd': createConfig({
                    modeConfig: {
                        mode: 'list',
                        displayOptions: { parseAnsiColors: true },
                        activationOptions: {},
                    },
                }),
            });
            // ANSI red text - will be converted to HTML with span
            stdout.set(['\x1b[31mred text\x1b[0m']);

            const { container } = render(ListDisplay);

            // When parseAnsiColors is true, ANSI codes are converted to HTML spans
            expect(container.innerHTML).toContain('<span');
        });

        it('uses text node when parseAnsiColors is false', () => {
            cmdConfig.set({
                'test-cmd': createConfig({
                    modeConfig: {
                        mode: 'list',
                        displayOptions: { parseAnsiColors: false },
                        activationOptions: {},
                    },
                }),
            });
            stdout.set(['plain text']);

            const { container } = render(ListDisplay);

            expect(container.textContent).toContain('plain text');
        });
    });

    describe('item selection', () => {
        it('first item is selected by default', () => {
            stdout.set(['item1', 'item2', 'item3']);

            const { container } = render(ListDisplay);

            const firstItem = container.querySelector('#item-0');
            expect(firstItem?.classList.contains('item-selected')).toBe(true);
        });

        it('non-selected items have item-hover class', () => {
            stdout.set(['item1', 'item2', 'item3']);

            const { container } = render(ListDisplay);

            const secondItem = container.querySelector('#item-1');
            expect(secondItem?.classList.contains('item-hover')).toBe(true);
        });
    });

    describe('click activation', () => {
        it('click on item triggers activation with item text', async () => {
            stdout.set(['clickable item']);

            const { container } = render(ListDisplay);

            const itemInner = container.querySelector('.list-item-inner');
            await fireEvent.click(itemInner!);

            expect(mockWriteText).toHaveBeenCalledWith('clickable item');
        });

        it('click sets selectedIndex to clicked item', async () => {
            stdout.set(['item1', 'item2', 'item3']);

            const { container } = render(ListDisplay);

            const secondItemInner = container.querySelectorAll('.list-item-inner')[1];
            await fireEvent.click(secondItemInner);

            // After click, second item should be selected
            const secondItem = container.querySelector('#item-1');
            expect(secondItem?.classList.contains('item-selected')).toBe(true);
        });
    });

    describe('right-click (context menu)', () => {
        it('right-click triggers activation with openContaining=true', async () => {
            cmdConfig.set({
                'test-cmd': createConfig({
                    modeConfig: {
                        mode: 'list',
                        displayOptions: {},
                        activationOptions: {
                            activateAction: 'open',
                            isPath: true,
                        },
                    },
                }),
            });
            stdout.set(['/path/to/file.txt']);
            mockInvoke.mockImplementation((cmd: string) => {
                if (cmd === 'trim_path') return Promise.resolve('/path/to');
                return Promise.resolve(undefined);
            });

            const { container } = render(ListDisplay);

            const itemInner = container.querySelector('.list-item-inner');
            await fireEvent.contextMenu(itemInner!);

            // Should call trim_path for openContaining
            expect(mockInvoke).toHaveBeenCalledWith('trim_path', { path: '/path/to/file.txt' });
        });

        it('right-click prevents context menu', async () => {
            stdout.set(['item']);

            const { container } = render(ListDisplay);

            const itemInner = container.querySelector('.list-item-inner');
            const event = new MouseEvent('contextmenu', { bubbles: true });
            const preventDefaultSpy = vi.spyOn(event, 'preventDefault');

            itemInner?.dispatchEvent(event);

            expect(preventDefaultSpy).toHaveBeenCalled();
        });
    });

    describe('status bar updates', () => {
        it('updates status bar with copy action when activateAction is copy', async () => {
            cmdConfig.set({
                'test-cmd': createConfig({
                    modeConfig: {
                        mode: 'list',
                        displayOptions: {},
                        activationOptions: { activateAction: 'copy' },
                    },
                }),
            });
            stdout.set(['item']);

            render(ListDisplay);

            // Wait for reactive statement to run
            await vi.waitFor(() => {
                const state = get(statusBar);
                expect(state.actions.some((a) => a.label === 'copy')).toBe(true);
            });
        });

        it('updates status bar with open action when activateAction is open', async () => {
            cmdConfig.set({
                'test-cmd': createConfig({
                    modeConfig: {
                        mode: 'list',
                        displayOptions: {},
                        activationOptions: { activateAction: 'open' },
                    },
                }),
            });
            stdout.set(['item']);

            render(ListDisplay);

            await vi.waitFor(() => {
                const state = get(statusBar);
                expect(state.actions.some((a) => a.label === 'open')).toBe(true);
            });
        });

        it('shows enter key when runOnEnter is false', async () => {
            cmdConfig.set({
                'test-cmd': createConfig({
                    runOnEnter: false,
                }),
            });
            stdout.set(['item']);

            render(ListDisplay);

            await vi.waitFor(() => {
                const state = get(statusBar);
                expect(state.actions.some((a) => a.key === keySymbols.enter)).toBe(true);
            });
        });

        it('shows Cmd+Enter when runOnEnter is true', async () => {
            cmdConfig.set({
                'test-cmd': createConfig({
                    runOnEnter: true,
                }),
            });
            stdout.set(['item']);

            render(ListDisplay);

            await vi.waitFor(() => {
                const state = get(statusBar);
                expect(state.actions.some((a) => a.key.includes(keySymbols.cmd))).toBe(true);
            });
        });

        it('shows Cmd+O reveal action when isPath is true', async () => {
            cmdConfig.set({
                'test-cmd': createConfig({
                    modeConfig: {
                        mode: 'list',
                        displayOptions: {},
                        activationOptions: { isPath: true },
                    },
                }),
            });
            stdout.set(['item']);

            render(ListDisplay);

            await vi.waitFor(() => {
                const state = get(statusBar);
                expect(state.actions.some((a) => a.label === 'reveal')).toBe(true);
            });
        });

        it('does not show reveal action when isPath is false', async () => {
            cmdConfig.set({
                'test-cmd': createConfig({
                    modeConfig: {
                        mode: 'list',
                        displayOptions: {},
                        activationOptions: { isPath: false },
                    },
                }),
            });
            stdout.set(['item']);

            render(ListDisplay);

            await vi.waitFor(() => {
                const state = get(statusBar);
                expect(state.actions.every((a) => a.label !== 'reveal')).toBe(true);
            });
        });

        it('shows item count when hideCount is false', async () => {
            cmdConfig.set({
                'test-cmd': createConfig({
                    modeConfig: {
                        mode: 'list',
                        displayOptions: { hideCount: false },
                        activationOptions: {},
                    },
                }),
            });
            stdout.set(['item1', 'item2', 'item3']);

            render(ListDisplay);

            await vi.waitFor(() => {
                const state = get(statusBar);
                expect(state.count).toBe('3 items');
            });
        });

        it('hides count when hideCount is true', async () => {
            cmdConfig.set({
                'test-cmd': createConfig({
                    modeConfig: {
                        mode: 'list',
                        displayOptions: { hideCount: true },
                        activationOptions: {},
                    },
                }),
            });
            stdout.set(['item1', 'item2', 'item3']);

            render(ListDisplay);

            await vi.waitFor(() => {
                const state = get(statusBar);
                expect(state.count).toBe('');
            });
        });
    });

    describe('onDestroy cleanup', () => {
        it('clears its own status bar on destroy', async () => {
            stdout.set(['item']);

            const { unmount } = render(ListDisplay);
            expect(get(statusBar).count).toBe('1 items');

            unmount();

            const state = get(statusBar);
            expect(state.actions).toEqual([]);
            expect(state.count).toBe('');
        });

        // App.svelte puts up "esc to clear" when the output empties, just before the list is
        // destroyed. Clearing it hid the status bar and made the panel jump.
        it('leaves a status bar something else set after it', async () => {
            stdout.set(['item']);

            const { unmount } = render(ListDisplay);
            const hint = { actions: [{ key: 'esc', label: 'to clear' }], count: '' };
            statusBar.set(hint);

            unmount();

            expect(get(statusBar)).toBe(hint);
        });
    });

    describe('edge cases', () => {
        it('handles empty list without crash', () => {
            stdout.set([]);

            expect(() => render(ListDisplay)).not.toThrow();
        });

        it('handles single item in list', () => {
            stdout.set(['single']);

            const { container } = render(ListDisplay);

            const items = container.querySelectorAll('.list-item');
            expect(items).toHaveLength(1);
        });

        it('single item - up/down arrow keys do not crash', async () => {
            stdout.set(['only-item']);

            const { container } = render(ListDisplay);

            // Arrow up on single item should not crash
            await fireEvent.keyDown(document.body, { key: 'ArrowUp' });
            await new Promise((resolve) => setTimeout(resolve, 30));

            const firstItem = container.querySelector('#item-0');
            expect(firstItem?.classList.contains('item-selected')).toBe(true);

            // Arrow down on single item should not crash
            await fireEvent.keyDown(document.body, { key: 'ArrowDown' });
            await new Promise((resolve) => setTimeout(resolve, 30));

            expect(firstItem?.classList.contains('item-selected')).toBe(true);
        });

        it('single item - multiple rapid arrow presses do not crash', async () => {
            stdout.set(['single']);

            render(ListDisplay);

            // Rapidly press up and down
            for (let i = 0; i < 10; i++) {
                await fireEvent.keyDown(document.body, { key: 'ArrowUp' });
                await fireEvent.keyDown(document.body, { key: 'ArrowDown' });
            }

            // Should not crash
            await new Promise((resolve) => setTimeout(resolve, 50));
        });

        it('selected item scrolls into view on navigation', async () => {
            stdout.set(['item1', 'item2', 'item3']);

            render(ListDisplay);

            // Navigate down to trigger scrollIntoView - the reactive statement
            // calls scrollIntoView when selectedIndex changes
            await fireEvent.keyDown(document.body, { key: 'ArrowDown' });
            await new Promise((resolve) => setTimeout(resolve, 30));

            // scrollIntoView should have been called (mocked on Element.prototype)
            expect(Element.prototype.scrollIntoView).toHaveBeenCalled();
        });
    });

    describe('arrow key navigation', () => {
        // These tests verify the debounce and handler setup
        // The actual hotkeys action is tested separately in hotkeys.test.ts

        it('arrow down increases selectedIndex (debounced)', async () => {
            stdout.set(['item1', 'item2', 'item3']);

            const { container } = render(ListDisplay);

            // Dispatch ArrowDown event on body
            await fireEvent.keyDown(document.body, { key: 'ArrowDown' });

            // Wait for debounce (16ms)
            await new Promise((resolve) => setTimeout(resolve, 30));

            // After arrow down, second item should be selected
            await vi.waitFor(() => {
                const secondItem = container.querySelector('#item-1');
                expect(secondItem?.classList.contains('item-selected')).toBe(true);
            });
        });

        it('arrow up decreases selectedIndex (debounced)', async () => {
            stdout.set(['item1', 'item2', 'item3']);

            const { container } = render(ListDisplay);

            // First go down to item 1
            await fireEvent.keyDown(document.body, { key: 'ArrowDown' });
            await new Promise((resolve) => setTimeout(resolve, 30));

            // Then go back up
            await fireEvent.keyDown(document.body, { key: 'ArrowUp' });
            await new Promise((resolve) => setTimeout(resolve, 30));

            // First item should be selected again
            await vi.waitFor(() => {
                const firstItem = container.querySelector('#item-0');
                expect(firstItem?.classList.contains('item-selected')).toBe(true);
            });
        });

        it('arrow up at index 0 stays at 0', async () => {
            stdout.set(['item1', 'item2']);

            const { container } = render(ListDisplay);

            // Try to go up from 0
            await fireEvent.keyDown(document.body, { key: 'ArrowUp' });
            await new Promise((resolve) => setTimeout(resolve, 30));

            // First item should still be selected
            const firstItem = container.querySelector('#item-0');
            expect(firstItem?.classList.contains('item-selected')).toBe(true);
        });

        it('arrow down at last item stays at last', async () => {
            stdout.set(['item1', 'item2']);

            const { container } = render(ListDisplay);

            // Go to last item
            await fireEvent.keyDown(document.body, { key: 'ArrowDown' });
            await new Promise((resolve) => setTimeout(resolve, 30));

            // Try to go down again
            await fireEvent.keyDown(document.body, { key: 'ArrowDown' });
            await new Promise((resolve) => setTimeout(resolve, 30));

            // Last item should still be selected
            await vi.waitFor(() => {
                const lastItem = container.querySelector('#item-1');
                expect(lastItem?.classList.contains('item-selected')).toBe(true);
            });
        });
    });

    describe('Enter key activation', () => {
        it('Enter key activates selected item when runOnEnter is false', async () => {
            cmdConfig.set({
                'test-cmd': createConfig({
                    runOnEnter: false,
                }),
            });
            stdout.set(['activate-me']);

            render(ListDisplay);

            await fireEvent.keyDown(document.body, { key: 'Enter' });

            // Wait for handler to execute
            await vi.waitFor(() => {
                expect(mockWriteText).toHaveBeenCalledWith('activate-me');
            });
        });

        it('Enter key does NOT activate when runOnEnter is true', async () => {
            cmdConfig.set({
                'test-cmd': createConfig({
                    runOnEnter: true,
                }),
            });
            stdout.set(['do-not-activate']);

            render(ListDisplay);

            await fireEvent.keyDown(document.body, { key: 'Enter' });
            await new Promise((resolve) => setTimeout(resolve, 50));

            // writeText should not be called
            expect(mockWriteText).not.toHaveBeenCalled();
        });

        it('Cmd/Ctrl+Enter activates regardless of runOnEnter', async () => {
            cmdConfig.set({
                'test-cmd': createConfig({
                    runOnEnter: true, // Would normally prevent Enter activation
                }),
            });
            stdout.set(['force-activate']);

            render(ListDisplay);

            await fireEvent.keyDown(document.body, { key: 'Enter', ctrlKey: true });

            await vi.waitFor(() => {
                expect(mockWriteText).toHaveBeenCalledWith('force-activate');
            });
        });

        // The plain Enter handler used to fire on Cmd+Enter as well
        it('Cmd+Enter activates once, not twice, when runOnEnter is false', async () => {
            cmdConfig.set({ 'test-cmd': createConfig({ runOnEnter: false }) });
            stdout.set(['once']);

            render(ListDisplay);

            await fireEvent.keyDown(document.body, { key: 'Enter', metaKey: true });
            await new Promise((resolve) => setTimeout(resolve, 50));

            expect(mockWriteText).toHaveBeenCalledTimes(1);
        });
    });

    describe('secondary action (Shift+Enter)', () => {
        const withSecondary = (runOnEnter: boolean) => createConfig({
            runOnEnter,
            modeConfig: {
                mode: 'list',
                displayOptions: {},
                activationOptions: {
                    activateAction: 'copy',
                    label: 'copy id',
                    extractorRegexBody: '\\S+$',
                    secondaryAction: {
                        activateAction: 'command',
                        commandPath: '/usr/local/bin/open-session',
                        label: 'open',
                    },
                },
            },
        });

        it('Shift+Enter runs only the secondary action on the selected item', async () => {
            cmdConfig.set({ 'test-cmd': withSecondary(false) });
            stdout.set(['first abc', 'second def']);

            render(ListDisplay);

            await fireEvent.keyDown(document.body, { key: 'ArrowDown' });
            await fireEvent.keyDown(document.body, { key: 'Enter', shiftKey: true });

            await vi.waitFor(() => {
                expect(mockInvoke).toHaveBeenCalledWith('spawn_detached', {
                    program: '/usr/local/bin/open-session',
                    arguments: ['def'],
                    current_dir: undefined,
                });
            });
            expect(mockWriteText).not.toHaveBeenCalled();
        });

        it('Enter runs only the primary action', async () => {
            cmdConfig.set({ 'test-cmd': withSecondary(false) });
            stdout.set(['first abc']);

            render(ListDisplay);

            await fireEvent.keyDown(document.body, { key: 'Enter' });

            await vi.waitFor(() => {
                expect(mockWriteText).toHaveBeenCalledWith('abc');
            });
            expect(mockInvoke).not.toHaveBeenCalledWith('spawn_detached', expect.anything());
        });

        it('with runOnEnter, Shift+Enter does nothing and Cmd+Shift+Enter runs the secondary action', async () => {
            cmdConfig.set({ 'test-cmd': withSecondary(true) });
            stdout.set(['first abc']);

            render(ListDisplay);

            await fireEvent.keyDown(document.body, { key: 'Enter', shiftKey: true });
            await new Promise((resolve) => setTimeout(resolve, 50));
            expect(mockInvoke).not.toHaveBeenCalledWith('spawn_detached', expect.anything());

            await fireEvent.keyDown(document.body, { key: 'Enter', shiftKey: true, metaKey: true });

            await vi.waitFor(() => {
                expect(mockInvoke).toHaveBeenCalledWith('spawn_detached', expect.objectContaining({ arguments: ['abc'] }));
            });
            expect(mockWriteText).not.toHaveBeenCalled();
        });

        it('Shift+Enter does nothing when there is no secondary action', async () => {
            stdout.set(['item']);

            render(ListDisplay);

            await fireEvent.keyDown(document.body, { key: 'Enter', shiftKey: true });
            await new Promise((resolve) => setTimeout(resolve, 50));

            expect(mockWriteText).not.toHaveBeenCalled();
            expect(mockInvoke).not.toHaveBeenCalledWith('hide_main');
        });

        it.each([
            [false, `${keySymbols.shift}+${keySymbols.enter}`],
            [true, `${keySymbols.cmd}+${keySymbols.shift}+${keySymbols.enter}`],
        ])('shows both actions with their labels in the status bar (runOnEnter: %s)', async (runOnEnter, secondaryKey) => {
            cmdConfig.set({ 'test-cmd': withSecondary(runOnEnter) });
            stdout.set(['item 1']);

            render(ListDisplay);

            await vi.waitFor(() => {
                const { actions } = get(statusBar);
                expect(actions[0].label).toBe('copy id');
                expect(actions[1]).toEqual({ key: secondaryKey, label: 'open' });
            });
        });

        it('labels an unlabelled secondary action with its action name', async () => {
            cmdConfig.set({
                'test-cmd': createConfig({
                    modeConfig: {
                        mode: 'list',
                        displayOptions: {},
                        activationOptions: { activateAction: 'copy', secondaryAction: { activateAction: 'open' } },
                    },
                }),
            });
            stdout.set(['item']);

            render(ListDisplay);

            await vi.waitFor(() => {
                expect(get(statusBar).actions.map((a) => a.label)).toEqual(['copy', 'open']);
            });
        });
    });

    describe('items that span several lines', () => {
        it('keeps the newlines inside an item split by a custom lineSplitter', () => {
            cmdConfig.set({
                'test-cmd': createConfig({
                    modeConfig: {
                        mode: 'list',
                        displayOptions: { lineSplitter: '\n\x1e', parseAnsiColors: false },
                        activationOptions: { activateAction: 'copy' },
                    },
                }),
            });
            stdout.set(['name one', 'preview one', '\x1ename two', 'preview two']);

            const { container } = render(ListDisplay);

            const rows = container.querySelectorAll('.row-text');
            expect(rows).toHaveLength(2);
            expect(rows[0].textContent).toBe('name one\npreview one');
            expect(rows[1].textContent).toBe('name two\npreview two');
            expect(rows[0].classList.contains('whitespace-pre-line')).toBe(true);
        });
    });

    describe('Cmd/Ctrl+O reveal', () => {
        it('Cmd/Ctrl+O reveals containing folder when isPath is true', async () => {
            cmdConfig.set({
                'test-cmd': createConfig({
                    modeConfig: {
                        mode: 'list',
                        displayOptions: {},
                        activationOptions: {
                            activateAction: 'open',
                            isPath: true,
                        },
                    },
                }),
            });
            stdout.set(['/path/to/file.txt']);
            mockInvoke.mockImplementation((cmd: string) => {
                if (cmd === 'trim_path') return Promise.resolve('/path/to');
                return Promise.resolve(undefined);
            });

            render(ListDisplay);

            await fireEvent.keyDown(document.body, { key: 'o', ctrlKey: true });

            await vi.waitFor(() => {
                expect(mockInvoke).toHaveBeenCalledWith('trim_path', { path: '/path/to/file.txt' });
            });
        });

        it('Cmd/Ctrl+O does nothing when isPath is false', async () => {
            cmdConfig.set({
                'test-cmd': createConfig({
                    modeConfig: {
                        mode: 'list',
                        displayOptions: {},
                        activationOptions: {
                            isPath: false,
                        },
                    },
                }),
            });
            stdout.set(['not a path']);

            render(ListDisplay);

            await fireEvent.keyDown(document.body, { key: 'o', ctrlKey: true });
            await new Promise((resolve) => setTimeout(resolve, 50));

            // trim_path should not be called
            expect(mockInvoke).not.toHaveBeenCalledWith('trim_path', expect.anything());
        });
    });

    describe('row icons', () => {
        function pathConfig(displayOptions: Record<string, boolean> = {}) {
            cmdConfig.set({
                'test-cmd': createConfig({
                    modeConfig: {
                        mode: 'list',
                        displayOptions,
                        activationOptions: { activateAction: 'open', isPath: true },
                    },
                }),
            });
        }

        it('renders one icon tile per row when isPath is true', () => {
            pathConfig();
            stdout.set(['/x/a.js', '/x/b']);

            const { container } = render(ListDisplay);

            const tiles = container.querySelectorAll('.row-icon');
            expect(tiles).toHaveLength(2);
            expect(tiles[0].querySelector('[data-kind="js"]')).toBeTruthy();
            expect(tiles[1].querySelector('[data-kind="file"]')).toBeTruthy();
        });

        it('renders no icon tiles when isPath is false', () => {
            cmdConfig.set({
                'test-cmd': createConfig({
                    modeConfig: {
                        mode: 'list',
                        displayOptions: {},
                        activationOptions: { isPath: false },
                    },
                }),
            });
            stdout.set(['/x/a.js']);

            const { container } = render(ListDisplay);

            expect(container.querySelectorAll('.row-icon')).toHaveLength(0);
        });

        it('renders no icon tiles when isPath is not set', () => {
            stdout.set(['/x/a.js']);

            const { container } = render(ListDisplay);

            expect(container.querySelectorAll('.row-icon')).toHaveLength(0);
        });

        it('picks the icon from ANSI-stripped text when colours are parsed', () => {
            pathConfig({ parseAnsiColors: true });
            stdout.set(['\x1b[31m/x/a.js\x1b[0m']);

            const { container } = render(ListDisplay);

            expect(container.querySelector('.row-icon [data-kind="js"]')).toBeTruthy();
        });

        it('picks the icon from ANSI-stripped text when colours are not parsed', () => {
            pathConfig({ parseAnsiColors: false });
            stdout.set(['\x1b[31m/x/a.js\x1b[0m']);

            const { container } = render(ListDisplay);

            expect(container.querySelector('.row-icon [data-kind="js"]')).toBeTruthy();
        });

        it('icon updates when the output changes', async () => {
            pathConfig();
            stdout.set(['/x/a.js']);

            const { container } = render(ListDisplay);
            stdout.set(['/x/a.png']);

            await vi.waitFor(() => {
                expect(container.querySelector('.row-icon [data-kind="image"]')).toBeTruthy();
            });
            expect(container.querySelector('.row-icon [data-kind="js"]')).toBeNull();
        });

        it('keeps the icon and hint out of the row text', () => {
            pathConfig();
            stdout.set(['/x/a.js']);

            const { container } = render(ListDisplay);

            expect(container.querySelector('.row-text')?.textContent?.trim()).toBe('/x/a.js');
        });

        it('puts the kind on the tile too (themes colour icons by it), matching the icon', () => {
            pathConfig();
            stdout.set(['/x/a.py', '/x/b.mov', '/x/c']);

            const { container } = render(ListDisplay);

            const tiles = [...container.querySelectorAll('.row-icon')];
            expect(tiles.map((tile) => tile.getAttribute('data-kind'))).toEqual(['py', 'video', 'file']);
            for (const tile of tiles) {
                expect(tile.firstElementChild?.getAttribute('data-kind')).toBe(tile.getAttribute('data-kind'));
            }
        });

        describe('with an extractor regex', () => {
            function extractorConfig(activationOptions: ActivationOptions) {
                cmdConfig.set({
                    'test-cmd': createConfig({
                        modeConfig: { mode: 'list', displayOptions: {}, activationOptions },
                    }),
                });
            }

            function tileKinds(container: HTMLElement) {
                return [...container.querySelectorAll('.row-icon')].map((tile) => tile.getAttribute('data-kind'));
            }

            // grep-style output: the whole line's "extension" would be "ts:12: const x = 1"
            const GREP_LINE = 'src/app.ts:12: const x = 1';
            const GREP_PATH = { extractorRegexBody: '^(.+?):\\d+:', extractorGroup: 1 };

            it('picks the icon from the extracted path, the same text Cmd/Ctrl+O reveals', async () => {
                extractorConfig({ activateAction: 'open', isPath: true, ...GREP_PATH });
                stdout.set([GREP_LINE]);
                mockInvoke.mockImplementation((cmd: string) =>
                    Promise.resolve(cmd === 'trim_path' ? 'src' : undefined));

                const { container } = render(ListDisplay);

                expect(tileKinds(container)).toEqual(['ts']);
                await fireEvent.keyDown(document.body, { key: 'o', ctrlKey: true });
                await vi.waitFor(() => {
                    expect(mockInvoke).toHaveBeenCalledWith('trim_path', { path: 'src/app.ts' });
                });
            });

            it('uses the whole match when no group is set', () => {
                extractorConfig({ isPath: true, extractorRegexBody: '\\S+\\.py' });
                stdout.set(['run /x/tool.py now']);

                const { container } = render(ListDisplay);

                expect(tileKinds(container)).toEqual(['py']);
            });

            it('goes by the whole line when the regex does not match', () => {
                extractorConfig({ isPath: true, extractorRegexBody: '^\\d+$' });
                stdout.set(['/x/a.png']);

                const { container } = render(ListDisplay);

                expect(tileKinds(container)).toEqual(['image']);
            });

            it('goes by the whole line when the group does not exist', () => {
                extractorConfig({ isPath: true, extractorRegexBody: '(\\w+)\\.png', extractorGroup: 3 });
                stdout.set(['/x/a.png']);

                const { container } = render(ListDisplay);

                expect(tileKinds(container)).toEqual(['image']);
            });

            it('still shows every row when the regex is invalid', () => {
                extractorConfig({ isPath: true, extractorRegexBody: '[oops' });
                stdout.set(['/x/a.png', '/x/b.js']);

                const { container } = render(ListDisplay);

                expect(tileKinds(container)).toEqual(['image', 'js']);
                expect([...container.querySelectorAll('.row-text')].map((row) => row.textContent?.trim()))
                    .toEqual(['/x/a.png', '/x/b.js']);
            });

            it('follows a change to the extractor without new output', async () => {
                extractorConfig({ isPath: true });
                stdout.set([GREP_LINE]);

                const { container } = render(ListDisplay);
                expect(tileKinds(container)).toEqual(['file']);

                extractorConfig({ isPath: true, ...GREP_PATH });

                await vi.waitFor(() => {
                    expect(tileKinds(container)).toEqual(['ts']);
                });
            });
        });
    });

    describe('selected row hint', () => {
        // Every row has a hint slot (so selection never re-wraps text); only the selected one is visible
        const visibleHints = (container: HTMLElement) => container.querySelectorAll('.row-hint:not(.row-hint-hidden)');

        it('reserves a hint slot on every row', () => {
            stdout.set(['item1', 'item2', 'item3']);

            const { container } = render(ListDisplay);

            for (const row of container.querySelectorAll('.list-item')) {
                expect(row.querySelectorAll('.row-hint')).toHaveLength(1);
            }
        });

        it('shows the hint only on the selected row', () => {
            stdout.set(['item1', 'item2', 'item3']);

            const { container } = render(ListDisplay);

            expect(visibleHints(container)).toHaveLength(1);
            expect(visibleHints(container)[0].closest('.list-item')?.id).toBe('item-0');
        });

        it('moves the hint with arrow key navigation', async () => {
            stdout.set(['item1', 'item2', 'item3']);

            const { container } = render(ListDisplay);

            await fireEvent.keyDown(document.body, { key: 'ArrowDown' });
            await new Promise((resolve) => setTimeout(resolve, 30));

            await vi.waitFor(() => {
                expect(visibleHints(container)[0]?.closest('.list-item')?.id).toBe('item-1');
            });
            expect(visibleHints(container)).toHaveLength(1);
            expect(container.querySelector('#item-0 .row-hint')?.classList.contains('row-hint-hidden')).toBe(true);
        });

        it('moves the hint to a clicked row', async () => {
            stdout.set(['item1', 'item2', 'item3']);

            const { container } = render(ListDisplay);

            await fireEvent.click(container.querySelectorAll('.list-item-inner')[2]);

            expect(visibleHints(container)).toHaveLength(1);
            expect(visibleHints(container)[0].closest('.list-item')?.id).toBe('item-2');
        });

        it('shows the enter key when runOnEnter is false', () => {
            cmdConfig.set({ 'test-cmd': createConfig({ runOnEnter: false }) });
            stdout.set(['item']);

            const { container } = render(ListDisplay);

            expect(visibleHints(container)[0]?.textContent).toBe(keySymbols.enter);
        });

        it('shows Cmd+Enter when runOnEnter is true', () => {
            cmdConfig.set({ 'test-cmd': createConfig({ runOnEnter: true }) });
            stdout.set(['item']);

            const { container } = render(ListDisplay);

            expect(visibleHints(container)[0]?.textContent).toBe(`${keySymbols.cmd}+${keySymbols.enter}`);
        });

        it.each([false, true])('matches the status bar primary key (runOnEnter: %s)', async (runOnEnter) => {
            cmdConfig.set({ 'test-cmd': createConfig({ runOnEnter }) });
            stdout.set(['item']);

            const { container } = render(ListDisplay);

            await vi.waitFor(() => {
                expect(get(statusBar).actions[0]?.key).toBe(visibleHints(container)[0]?.textContent);
            });
        });

        it('is hidden from screen readers', () => {
            stdout.set(['item']);

            const { container } = render(ListDisplay);

            expect(container.querySelector('.row-hint')?.getAttribute('aria-hidden')).toBe('true');
        });

        it('renders no hint when the list is empty', () => {
            stdout.set([]);

            const { container } = render(ListDisplay);

            expect(container.querySelectorAll('.row-hint')).toHaveLength(0);
        });
    });

    describe('Cmd/Ctrl+J/K navigation', () => {
        const pause = () => new Promise((resolve) => setTimeout(resolve, 30));
        const selectedId = (container: HTMLElement) => container.querySelector('.item-selected')?.id;

        it('Ctrl+J moves down and Ctrl+K moves up', async () => {
            stdout.set(['item1', 'item2', 'item3']);

            const { container } = render(ListDisplay);

            await fireEvent.keyDown(document.body, { key: 'j', code: 'KeyJ', ctrlKey: true });
            await pause();
            await vi.waitFor(() => expect(selectedId(container)).toBe('item-1'));

            await fireEvent.keyDown(document.body, { key: 'k', code: 'KeyK', ctrlKey: true });
            await pause();
            await vi.waitFor(() => expect(selectedId(container)).toBe('item-0'));
        });

        it('Cmd+J and Cmd+K work too', async () => {
            stdout.set(['item1', 'item2', 'item3']);

            const { container } = render(ListDisplay);

            await fireEvent.keyDown(document.body, { key: 'j', code: 'KeyJ', metaKey: true });
            await pause();
            await fireEvent.keyDown(document.body, { key: 'j', code: 'KeyJ', metaKey: true });
            await pause();
            await vi.waitFor(() => expect(selectedId(container)).toBe('item-2'));

            await fireEvent.keyDown(document.body, { key: 'k', code: 'KeyK', metaKey: true });
            await pause();
            await vi.waitFor(() => expect(selectedId(container)).toBe('item-1'));
        });

        it('works when Ctrl+letter gives a control character as the key (macOS)', async () => {
            stdout.set(['item1', 'item2']);

            const { container } = render(ListDisplay);

            await fireEvent.keyDown(document.body, { key: '\n', code: 'KeyJ', ctrlKey: true });
            await pause();

            await vi.waitFor(() => expect(selectedId(container)).toBe('item-1'));
        });

        it('stays within the list at both ends', async () => {
            stdout.set(['item1', 'item2']);

            const { container } = render(ListDisplay);

            await fireEvent.keyDown(document.body, { key: 'k', code: 'KeyK', ctrlKey: true });
            await pause();
            expect(selectedId(container)).toBe('item-0');

            for (let i = 0; i < 3; i++) {
                await fireEvent.keyDown(document.body, { key: 'j', code: 'KeyJ', ctrlKey: true });
                await pause();
            }
            await vi.waitFor(() => expect(selectedId(container)).toBe('item-1'));
        });

        it('plain j and k (typing) do not move the selection', async () => {
            stdout.set(['item1', 'item2']);

            const { container } = render(ListDisplay);

            await fireEvent.keyDown(document.body, { key: 'j', code: 'KeyJ' });
            await pause();
            await fireEvent.keyDown(document.body, { key: 'k', code: 'KeyK' });
            await pause();

            expect(selectedId(container)).toBe('item-0');
        });

        it('prevents the default action, even for repeats the debounce drops', async () => {
            stdout.set(['item1', 'item2', 'item3']);

            render(ListDisplay);

            const first = new KeyboardEvent('keydown', { key: 'k', code: 'KeyK', ctrlKey: true, bubbles: true, cancelable: true });
            const repeat = new KeyboardEvent('keydown', { key: 'k', code: 'KeyK', ctrlKey: true, bubbles: true, cancelable: true });
            document.body.dispatchEvent(first);
            document.body.dispatchEvent(repeat); // within the 16ms debounce window

            expect(first.defaultPrevented).toBe(true);
            expect(repeat.defaultPrevented).toBe(true);
        });

        it('Ctrl+J/K move the selection without also scrolling the panel by a step', async () => {
            stdout.set(['item1', 'item2', 'item3']);

            const { container } = render(ListDisplay);
            const scrollBy = stubPanelScroll();

            await fireEvent.keyDown(document.body, { key: 'j', code: 'KeyJ', ctrlKey: true });
            await pause();
            await vi.waitFor(() => expect(selectedId(container)).toBe('item-1'));
            await fireEvent.keyDown(document.body, { key: 'k', code: 'KeyK', metaKey: true });
            await pause();
            await vi.waitFor(() => expect(selectedId(container)).toBe('item-0'));

            expect(scrollBy).not.toHaveBeenCalled();
        });

        it('Ctrl+J never activates the selected item', async () => {
            stdout.set(['item1', 'item2']);

            render(ListDisplay);

            await fireEvent.keyDown(document.body, { key: '\n', code: 'KeyJ', ctrlKey: true });
            await pause();

            expect(mockWriteText).not.toHaveBeenCalled();
            expect(mockOpenPath).not.toHaveBeenCalled();
        });
    });
});
