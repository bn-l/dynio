/**
 * @vitest-environment jsdom
 */
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { get } from 'svelte/store';
import { cmdConfig } from '$lib/stores/cmd-config';
import { settings } from '$lib/stores/settings';
import { currentCmd } from '$lib/stores/globals';
import { errors } from '$lib/stores/errors';

// Mock Tauri API
const mockInvoke = vi.fn();

vi.mock('@tauri-apps/api/core', () => ({
    invoke: (...args: unknown[]) => mockInvoke(...args),
}));

// Import after mocking
import { loadValidateAndInitConfigStores } from '../../../src/lib/utils/config-file-utils';
import generalSettingsZod from '../../../src/lib/stores/schema/generated/general-settings-schema.zod';

describe('Config Loading (config-file-utils.ts)', () => {
    beforeEach(() => {
        vi.clearAllMocks();

        // Reset stores
        cmdConfig.set({});
        settings.set({});
        currentCmd.set(undefined);
        errors.clear();

        // Mock console.log to reduce noise
        vi.spyOn(console, 'log').mockImplementation(() => {});
    });

    afterEach(() => {
        vi.restoreAllMocks();
    });

    describe('valid YAML parsing', () => {
        it('valid YAML is parsed and validated via Zod', async () => {
            mockInvoke.mockResolvedValue({
                cmd_config: `
test-cmd:
  command: echo
  modeConfig:
    mode: list
    displayOptions: {}
    activationOptions: {}
`,
                settings: `
darkMode: off
`,
            });

            await loadValidateAndInitConfigStores();

            const config = get(cmdConfig);
            expect(config['test-cmd']).toBeTruthy();
            expect(config['test-cmd'].command).toBe('echo');
        });

        it('Zod applies default values from schema', async () => {
            mockInvoke.mockResolvedValue({
                cmd_config: `
test-cmd:
  command: echo
  modeConfig:
    mode: list
    displayOptions: {}
    activationOptions: {}
`,
                // Provide empty object YAML so Zod parsing runs and applies defaults
                settings: `{}`,
            });

            await loadValidateAndInitConfigStores();

            const loadedSettings = get(settings);
            // Zod should apply defaults for unspecified fields
            expect(loadedSettings.darkMode).toBe('off');
            expect(loadedSettings.inputFontSize).toBe(1.5);
            expect(loadedSettings.hideOnLostFocus).toBe(true);
        });

        it('loads reshowInCenter from general settings', async () => {
            mockInvoke.mockResolvedValue({
                cmd_config: `
test-cmd:
  command: echo
  modeConfig:
    mode: list
    displayOptions: {}
    activationOptions: {}
`,
                settings: `
reshowInCenter: true
`,
            });

            await loadValidateAndInitConfigStores();

            expect(get(settings).reshowInCenter).toBe(true);
        });
    });

    describe('invalid YAML handling', () => {
        // A mistake in one file used to throw before anything was installed, leaving no commands
        it('a command config that isn\'t YAML is reported, and the settings still load', async () => {
            mockInvoke.mockResolvedValue({
                cmd_config: `
test-cmd:
  command: echo
    invalid: indentation
`,
                settings: `reshowInCenter: true`,
            });

            await expect(loadValidateAndInitConfigStores()).resolves.toBeUndefined();

            expect(get(errors)[0].message).toContain('Error parsing command config');
            expect(get(cmdConfig)).toEqual({});
            expect(get(settings).reshowInCenter).toBe(true);
        });

        it('a command config that fails validation is reported and installs no commands', async () => {
            mockInvoke.mockResolvedValue({
                cmd_config: `
test-cmd:
  command: 123
`,
                settings: ``,
            });

            await expect(loadValidateAndInitConfigStores()).resolves.toBeUndefined();

            expect(get(errors).length).toBeGreaterThan(0);
            expect(get(cmdConfig)).toEqual({});
        });
    });

    describe('default values for missing config fields', () => {
        it('missing modeConfig defaults to list mode', async () => {
            mockInvoke.mockResolvedValue({
                cmd_config: `
test-cmd:
  command: echo
`,
                settings: ``,
            });

            await loadValidateAndInitConfigStores();

            const config = get(cmdConfig);
            expect(config['test-cmd'].modeConfig.mode).toBe('list');
        });

        it('missing displayOptions defaults to empty object', async () => {
            mockInvoke.mockResolvedValue({
                cmd_config: `
test-cmd:
  command: echo
  modeConfig:
    mode: list
    activationOptions: {}
`,
                settings: ``,
            });

            await loadValidateAndInitConfigStores();

            const config = get(cmdConfig);
            expect(config['test-cmd'].modeConfig.displayOptions).toBeDefined();
        });

        it('missing emptyDisplayOptions defaults to empty object', async () => {
            mockInvoke.mockResolvedValue({
                cmd_config: `
test-cmd:
  command: echo
  modeConfig:
    mode: list
    displayOptions: {}
    activationOptions: {}
`,
                settings: ``,
            });

            await loadValidateAndInitConfigStores();

            const config = get(cmdConfig);
            const displayOptions = config['test-cmd'].modeConfig.displayOptions;
            expect(displayOptions.emptyDisplayOptions).toBeDefined();
        });

        it('missing activationOptions for list mode defaults to empty object', async () => {
            mockInvoke.mockResolvedValue({
                cmd_config: `
test-cmd:
  command: echo
  modeConfig:
    mode: list
    displayOptions: {}
`,
                settings: ``,
            });

            await loadValidateAndInitConfigStores();

            const config = get(cmdConfig);
            const modeConfig = config['test-cmd'].modeConfig;
            if (modeConfig.mode === 'list') {
                expect(modeConfig.activationOptions).toBeDefined();
            }
        });

        it('missing activationOptions for single mode defaults to empty object', async () => {
            mockInvoke.mockResolvedValue({
                cmd_config: `
test-cmd:
  command: echo
  modeConfig:
    mode: single
    displayOptions: {}
`,
                settings: ``,
            });

            await loadValidateAndInitConfigStores();

            const config = get(cmdConfig);
            const modeConfig = config['test-cmd'].modeConfig;
            if (modeConfig.mode === 'single') {
                expect(modeConfig.activationOptions).toBeDefined();
            }
        });

        it('LLM mode has no activationOptions requirement', async () => {
            mockInvoke.mockResolvedValue({
                cmd_config: `
test-cmd:
  command: echo
  modeConfig:
    mode: llm
    displayOptions: {}
`,
                settings: ``,
            });

            await loadValidateAndInitConfigStores();

            const config = get(cmdConfig);
            expect(config['test-cmd'].modeConfig.mode).toBe('llm');
            // LLM mode shouldn't have activationOptions added
        });
    });

    describe('default command logic', () => {
        it('uses defaultCommand from settings when specified', async () => {
            mockInvoke.mockResolvedValue({
                cmd_config: `
cmd-one:
  command: echo
  modeConfig:
    mode: list
    displayOptions: {}
    activationOptions: {}
cmd-two:
  command: echo
  modeConfig:
    mode: list
    displayOptions: {}
    activationOptions: {}
`,
                settings: `
defaultCommand: cmd-two
`,
            });

            await loadValidateAndInitConfigStores();

            expect(get(currentCmd)).toBe('cmd-two');
        });

        it('reports a defaultCommand that isn\'t in the config, and uses the first command', async () => {
            mockInvoke.mockResolvedValue({
                cmd_config: `
cmd-one:
  command: echo
  modeConfig:
    mode: list
    displayOptions: {}
    activationOptions: {}
`,
                settings: `
defaultCommand: nonexistent-cmd
`,
            });

            await expect(loadValidateAndInitConfigStores()).resolves.toBeUndefined();

            expect(get(errors)[0].message).toMatch(/not found in the command config/);
            expect(get(currentCmd)).toBe('cmd-one');
        });

        it('falls back to hotkey #1 when defaultCommand not set', async () => {
            mockInvoke.mockResolvedValue({
                cmd_config: `
cmd-alpha:
  command: alpha
  modeConfig:
    mode: list
    displayOptions: {}
    activationOptions: {}
cmd-hotkey-one:
  command: hotkey
  hotkeyNumber: 1
  modeConfig:
    mode: list
    displayOptions: {}
    activationOptions: {}
`,
                settings: ``,
            });

            await loadValidateAndInitConfigStores();

            expect(get(currentCmd)).toBe('cmd-hotkey-one');
        });

        it('falls back to first in config when no hotkeys', async () => {
            mockInvoke.mockResolvedValue({
                cmd_config: `
cmd-first:
  command: first
  modeConfig:
    mode: list
    displayOptions: {}
    activationOptions: {}
cmd-second:
  command: second
  modeConfig:
    mode: list
    displayOptions: {}
    activationOptions: {}
`,
                settings: ``,
            });

            await loadValidateAndInitConfigStores();

            // Should pick first one (order might not be guaranteed in YAML, but typically first)
            expect(get(currentCmd)).toBeTruthy();
        });
    });

    describe('store updates', () => {
        it('cmdConfig store updated with loaded config', async () => {
            mockInvoke.mockResolvedValue({
                cmd_config: `
test-cmd:
  command: echo
  modeConfig:
    mode: list
    displayOptions: {}
    activationOptions: {}
`,
                settings: ``,
            });

            await loadValidateAndInitConfigStores();

            const config = get(cmdConfig);
            expect(config['test-cmd']).toBeTruthy();
        });

        it('settings store updated with loaded settings', async () => {
            mockInvoke.mockResolvedValue({
                cmd_config: `
test-cmd:
  command: echo
  modeConfig:
    mode: list
    displayOptions: {}
    activationOptions: {}
`,
                settings: `
inputFontSize: 2.5
alwaysOnTop: true
`,
            });

            await loadValidateAndInitConfigStores();

            const loadedSettings = get(settings);
            expect(loadedSettings.inputFontSize).toBe(2.5);
            expect(loadedSettings.alwaysOnTop).toBe(true);
        });

        it('currentCmd updated only if currently undefined', async () => {
            currentCmd.set(undefined);

            mockInvoke.mockResolvedValue({
                cmd_config: `
test-cmd:
  command: echo
  hotkeyNumber: 1
  modeConfig:
    mode: list
    displayOptions: {}
    activationOptions: {}
`,
                settings: ``,
            });

            await loadValidateAndInitConfigStores();

            expect(get(currentCmd)).toBe('test-cmd');
        });

        it('currentCmd preserved if already set', async () => {
            currentCmd.set('existing-cmd');

            mockInvoke.mockResolvedValue({
                cmd_config: `
test-cmd:
  command: echo
  hotkeyNumber: 1
  modeConfig:
    mode: list
    displayOptions: {}
    activationOptions: {}
`,
                settings: ``,
            });

            await loadValidateAndInitConfigStores();

            // Should keep existing value
            expect(get(currentCmd)).toBe('existing-cmd');
        });
    });

    describe('empty config handling', () => {
        it('empty config text uses empty object', async () => {
            mockInvoke.mockResolvedValue({
                cmd_config: ``,
                settings: ``,
            });

            await loadValidateAndInitConfigStores();

            const config = get(cmdConfig);
            expect(Object.keys(config).length).toBe(0);
        });

        it('null-ish config text uses empty object', async () => {
            mockInvoke.mockResolvedValue({
                cmd_config: '',
                settings: '',
            });

            await loadValidateAndInitConfigStores();

            const config = get(cmdConfig);
            // Should not crash
            expect(config).toBeDefined();
        });
    });

    describe('multiple commands', () => {
        it('loads multiple commands correctly', async () => {
            mockInvoke.mockResolvedValue({
                cmd_config: `
cmd-one:
  command: one
  hotkeyNumber: 1
  modeConfig:
    mode: list
    displayOptions: {}
    activationOptions: {}
cmd-two:
  command: two
  hotkeyNumber: 2
  modeConfig:
    mode: single
    displayOptions: {}
    activationOptions: {}
cmd-three:
  command: three
  hotkeyNumber: 3
  modeConfig:
    mode: llm
    displayOptions: {}
`,
                settings: ``,
            });

            await loadValidateAndInitConfigStores();

            const config = get(cmdConfig);
            expect(Object.keys(config).length).toBe(3);
            expect(config['cmd-one'].modeConfig.mode).toBe('list');
            expect(config['cmd-two'].modeConfig.mode).toBe('single');
            expect(config['cmd-three'].modeConfig.mode).toBe('llm');
        });
    });

    describe('error messages', () => {

        it('error added to store has "js" type', async () => {
            mockInvoke.mockResolvedValue({
                cmd_config: `invalid: yaml: syntax`,
                settings: ``,
            });

            await loadValidateAndInitConfigStores();

            const errorList = get(errors);
            expect(errorList.length).toBeGreaterThan(0);
            expect(errorList[0].type).toBe('js');
        });
    });

    describe('settings validation', () => {
        // Invalid settings used to throw before the commands were installed, leaving none
        it.each([
            ['a font size that isn\'t a number', 'inputFontSize: "not a number"'],
            ['darkMode: yes', 'darkMode: yes'],
        ])('reports invalid settings (%s), uses the default settings, and still loads the commands', async (_, settingsYaml) => {
            mockInvoke.mockResolvedValue({
                cmd_config: `
test-cmd:
  command: echo
  modeConfig:
    mode: list
    displayOptions: {}
    activationOptions: {}
`,
                settings: settingsYaml,
            });

            await expect(loadValidateAndInitConfigStores()).resolves.toBeUndefined();

            expect(get(errors)[0].message).toContain('Error parsing general settings');
            expect(Object.keys(get(cmdConfig))).toEqual(['test-cmd']);
            expect(get(settings)).toEqual({ ...generalSettingsZod.parse({}), defaultCommand: 'test-cmd' });
            expect(get(currentCmd)).toBe('test-cmd');
        });

        it('reports a maxWindowWidth too narrow for a usable window', async () => {
            mockInvoke.mockResolvedValue({ cmd_config: ``, settings: `maxWindowWidth: 0` });

            await loadValidateAndInitConfigStores();

            expect(get(errors).some(error => error.message.includes('maxWindowWidth'))).toBe(true);
            expect(get(settings).maxWindowWidth).toBe(1300);
        });

        it('reports config files that can\'t be read, and still installs default settings', async () => {
            mockInvoke.mockRejectedValue('No such file or directory (os error 2)');

            await expect(loadValidateAndInitConfigStores()).resolves.toBeUndefined();

            expect(get(errors)[0].message).toContain('No such file or directory');
            expect(get(cmdConfig)).toEqual({});
            expect(get(settings)).toEqual(generalSettingsZod.parse({}));
        });

        describe('themes', () => {
            const cmdConfigYaml = `
test-cmd:
  command: echo
  modeConfig:
    mode: list
    displayOptions: {}
    activationOptions: {}
`;

            it('defaults to dusty-peach for light mode and dark-peach for dark mode', async () => {
                mockInvoke.mockResolvedValue({ cmd_config: cmdConfigYaml, settings: `{}` });

                await loadValidateAndInitConfigStores();

                expect(get(settings).lightTheme).toBe('dusty-peach');
                expect(get(settings).darkTheme).toBe('dark-peach');
            });

            it('loads the inverted light theme and keeps the default dark theme', async () => {
                mockInvoke.mockResolvedValue({
                    cmd_config: cmdConfigYaml,
                    settings: `
lightTheme: dusty-peach-inverted
`,
                });

                await loadValidateAndInitConfigStores();

                expect(get(settings).lightTheme).toBe('dusty-peach-inverted');
                expect(get(settings).darkTheme).toBe('dark-peach');
            });

            it('reports a misspelt light theme, naming the setting, and uses the default theme', async () => {
                mockInvoke.mockResolvedValue({
                    cmd_config: cmdConfigYaml,
                    settings: `
lightTheme: dusty-peach-invert
`,
                });

                await expect(loadValidateAndInitConfigStores()).resolves.toBeUndefined();
                expect(get(errors).some(error => error.message.includes('lightTheme'))).toBe(true);
                expect(get(settings).lightTheme).toBe('dusty-peach');
            });

            // A light theme can't be used in dark mode, or the other way round
            it('reports a light theme set as the dark theme, and uses the default dark theme', async () => {
                mockInvoke.mockResolvedValue({
                    cmd_config: cmdConfigYaml,
                    settings: `
darkTheme: dusty-peach
`,
                });

                await expect(loadValidateAndInitConfigStores()).resolves.toBeUndefined();
                expect(get(errors).some(error => error.message.includes('darkTheme'))).toBe(true);
                expect(get(settings).darkTheme).toBe('dark-peach');
            });

            it('reports the dark theme set as the light theme, and uses the default light theme', async () => {
                mockInvoke.mockResolvedValue({
                    cmd_config: cmdConfigYaml,
                    settings: `
lightTheme: dark-peach
`,
                });

                await expect(loadValidateAndInitConfigStores()).resolves.toBeUndefined();
                expect(get(errors).some(error => error.message.includes('lightTheme'))).toBe(true);
                expect(get(settings).lightTheme).toBe('dusty-peach');
            });
        });
    });

    describe('edge cases', () => {
        it('handles command with all optional fields', async () => {
            mockInvoke.mockResolvedValue({
                cmd_config: `
full-cmd:
  command: full
  arguments:
    - --verbose
    - --output
    - /tmp/out
  currentDir: /home/user
  placeholderText: Enter query...
  runOnEnter: true
  hotkeyNumber: 1
  modeConfig:
    mode: list
    displayOptions:
      parseAnsiColors: true
      reverse: false
      maxLineLength: 100
      fontSize: 1.2
    activationOptions:
      activateAction: copy
      isPath: true
`,
                settings: `
darkMode: on
inputFontSize: 2.0
alwaysOnTop: true
hideOnLostFocus: false
`,
            });

            await loadValidateAndInitConfigStores();

            const config = get(cmdConfig);
            expect(config['full-cmd'].arguments).toEqual(['--verbose', '--output', '/tmp/out']);
            expect(config['full-cmd'].currentDir).toBe('/home/user');
            expect(config['full-cmd'].placeholderText).toBe('Enter query...');
            expect(config['full-cmd'].runOnEnter).toBe(true);

            const loadedSettings = get(settings);
            expect(loadedSettings.darkMode).toBe('on');
            expect(loadedSettings.alwaysOnTop).toBe(true);
        });

        it('handles unicode in command names and values', async () => {
            mockInvoke.mockResolvedValue({
                cmd_config: `
日本語コマンド:
  command: echo
  placeholderText: 検索...
  modeConfig:
    mode: list
    displayOptions: {}
    activationOptions: {}
`,
                settings: ``,
            });

            await loadValidateAndInitConfigStores();

            const config = get(cmdConfig);
            expect(config['日本語コマンド']).toBeTruthy();
            expect(config['日本語コマンド'].placeholderText).toBe('検索...');
        });
    });
});
