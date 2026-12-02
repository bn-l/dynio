/**
 * @vitest-environment jsdom
 */
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { get } from 'svelte/store';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';

const mockInvoke = vi.fn();
// The real Channel class is kept, so messages go through it as they would in the app
vi.mock('@tauri-apps/api/core', async importOriginal => ({
    ...await importOriginal<typeof import('@tauri-apps/api/core')>(),
    invoke: (...args: unknown[]) => mockInvoke(...args),
}));

import { stdout, running, exitCode, stdoutLock, query, stderr, trayOpen, currentCmd, currentTrayView } from '../../../src/lib/stores/globals';
import { cmdConfig } from '../../../src/lib/stores/cmd-config';
import { errors } from '../../../src/lib/stores/errors';
import type { CmdConfigItem } from '../../../src/lib/stores/schema/cmd-config-schema';
import { clearInput, startRun } from '../../../src/lib/stores/run';
import { lastRunChannel, send } from '../../helpers/runChannel';

function createConfig(overrides: Partial<CmdConfigItem> = {}): CmdConfigItem {
    return {
        command: 'test-program',
        modeConfig: { mode: 'list', displayOptions: {}, activationOptions: {} },
        ...overrides,
    };
}

function startedRun(input = 'query') {
    startRun(input);
    return lastRunChannel(mockInvoke);
}

describe('run.ts', () => {
    beforeEach(async () => {
        vi.clearAllMocks();
        vi.useFakeTimers();
        mockIPC(() => undefined);
        mockInvoke.mockResolvedValue(undefined);
        currentCmd.set('test-cmd');
        cmdConfig.set({ 'test-cmd': createConfig() });
        clearInput();
        trayOpen.set(false);
        currentTrayView.set('stdout');
        errors.clear();
        await vi.runAllTimersAsync();
        vi.clearAllMocks();
    });

    afterEach(() => {
        clearMocks();
        vi.useRealTimers();
    });

    describe('clearInput()', () => {
        it('resets query, stdout, stderr, running, exitCode, stdoutLock', () => {
            query.set('some query');
            stdout.set(['line1', 'line2']);
            stderr.set('error output');
            running.set(true);
            exitCode.set(1);
            stdoutLock.set(false);

            clearInput();

            expect(get(query)).toBe('');
            expect(get(stdout)).toEqual([]);
            expect(get(stderr)).toBe('');
            expect(get(running)).toBe(false);
            expect(get(exitCode)).toBe(undefined);
            expect(get(stdoutLock)).toBe(true);
        });

        it('calls stop_running', () => {
            clearInput();

            expect(mockInvoke).toHaveBeenCalledWith('stop_running');
        });
    });

    it('starts the run with its own channel for the output', () => {
        startRun('query');

        expect(mockInvoke).toHaveBeenCalledWith('run_program', expect.objectContaining({
            program: 'test-program',
            input: 'query',
            onEvent: lastRunChannel(mockInvoke),
        }));
        expect(get(running)).toBe(true);
    });

    describe('stdout', () => {
        it('opens the tray', async () => {
            const run = startedRun();

            send(run, { event: 'stdout', data: ['line 1', 'line 2'] });
            await vi.runAllTimersAsync();

            expect(get(trayOpen)).toBe(true);
        });

        it('shows the lines', () => {
            const run = startedRun();

            send(run, { event: 'stdout', data: ['line 1', 'line 2'] });

            expect(get(stdout)).toEqual(['line 1', 'line 2']);
        });

        it('reverses them with reverse: true', () => {
            cmdConfig.set({
                'test-cmd': createConfig({
                    modeConfig: { mode: 'list', displayOptions: { reverse: true }, activationOptions: {} },
                }),
            });
            const run = startedRun();

            send(run, { event: 'stdout', data: ['a', 'b', 'c'] });

            expect(get(stdout)).toEqual(['c', 'b', 'a']);
        });

        // A late message used to reopen the tray after Esc had closed it
        it('ignores output from a run stopped with Esc, and doesn\'t reopen the tray', async () => {
            const run = startedRun();
            clearInput();
            await vi.runAllTimersAsync();

            send(run, { event: 'stdout', data: ['late'] });
            await vi.runAllTimersAsync();

            expect(get(stdout)).toEqual([]);
            expect(get(trayOpen)).toBe(false);
        });

        it('keeps the old output for 800 ms after an empty update', async () => {
            const run = startedRun();
            stdout.set(['existing']);

            send(run, { event: 'stdout', data: [] });
            expect(get(stdout)).toEqual(['existing']);

            await vi.advanceTimersByTimeAsync(800);
            expect(get(stdout)).toEqual([]);
        });

        it('clears at once after more than three empty updates in a row', () => {
            const run = startedRun();
            stdout.set(['existing']);

            send(run, ...Array.from({ length: 4 }, () => ({ event: 'stdout' as const, data: [] })));

            expect(get(stdout)).toEqual([]);
        });

        it('waits noOutputTimeoutMs from the config before clearing', async () => {
            cmdConfig.set({ 'test-cmd': createConfig({ noOutputTimeoutMs: 200 }) });
            const run = startedRun();
            stdout.set(['existing']);

            send(run, { event: 'stdout', data: [] });

            await vi.advanceTimersByTimeAsync(199);
            expect(get(stdout)).toEqual(['existing']);
            await vi.advanceTimersByTimeAsync(1);
            expect(get(stdout)).toEqual([]);
        });

        it('starts counting empty updates again after output', () => {
            const run = startedRun();

            send(run, { event: 'stdout', data: [] }, { event: 'stdout', data: [] });
            send(run, { event: 'stdout', data: ['new'] });
            expect(get(stdout)).toEqual(['new']);

            send(run, { event: 'stdout', data: [] }, { event: 'stdout', data: [] }, { event: 'stdout', data: [] });
            expect(get(stdout)).toEqual(['new']);
        });
    });

    describe('stderr', () => {
        it('shows the lines', () => {
            const run = startedRun();

            send(run, { event: 'stderr', data: ['error line 1', 'error line 2'] });

            expect(get(stderr)).toBe('error line 1\nerror line 2');
        });

        it('opens the tray when there is some', async () => {
            const run = startedRun();

            send(run, { event: 'stderr', data: ['error'] });
            await vi.runAllTimersAsync();

            expect(get(trayOpen)).toBe(true);
        });

        it('doesn\'t open the tray when it\'s empty', async () => {
            const run = startedRun();

            send(run, { event: 'stderr', data: [''] });
            await vi.runAllTimersAsync();

            expect(get(trayOpen)).toBe(false);
        });

        it('leaves out lines matching stderrFilterRegex', () => {
            cmdConfig.set({
                'test-cmd': createConfig({
                    modeConfig: { mode: 'list', displayOptions: { stderrFilterRegex: '^DEBUG:' }, activationOptions: {} },
                }),
            });
            const run = startedRun();

            send(run, { event: 'stderr', data: ['DEBUG: ignored', 'ERROR: kept', 'DEBUG: also ignored'] });

            expect(get(stderr)).toBe('ERROR: kept');
        });

        it('doesn\'t open the tray if every line is filtered out', async () => {
            cmdConfig.set({
                'test-cmd': createConfig({
                    modeConfig: { mode: 'list', displayOptions: { stderrFilterRegex: '.*' }, activationOptions: {} },
                }),
            });
            const run = startedRun();

            send(run, { event: 'stderr', data: ['everything filtered'] });
            await vi.runAllTimersAsync();

            expect(get(trayOpen)).toBe(false);
        });
    });

    // An invalid regex throws when it's compiled. A message handler that throws would hold up
    // every later message on the channel, so the handler must not throw.
    describe('an invalid stderrFilterRegex', () => {
        it('is reported once, and the run\'s output is still all shown', () => {
            cmdConfig.set({
                'test-cmd': createConfig({
                    modeConfig: { mode: 'list', displayOptions: { stderrFilterRegex: '[unclosed' }, activationOptions: {} },
                }),
            });
            const run = startedRun();

            expect(() => send(
                run,
                { event: 'stderr', data: ['some error'] },
                { event: 'stdout', data: ['out'] },
                { event: 'exit', data: 0 },
            )).not.toThrow();

            expect(get(stderr)).toBe('some error');
            expect(get(stdout)).toEqual(['out']);
            expect(get(running)).toBe(false);
            expect(get(errors).filter(error => error.message.includes('stderrFilterRegex'))).toHaveLength(1);
        });
    });

    describe('exit and errors', () => {
        // Exit used to be debounced by 100 ms because it could arrive before the last output.
        // It's now always the run's last message.
        it('stops running as soon as the run exits, keeping its output', () => {
            const run = startedRun();

            send(run, { event: 'stdout', data: ['done'] }, { event: 'exit', data: 0 });

            expect(get(running)).toBe(false);
            expect(get(stdout)).toEqual(['done']);
        });

        it('an exit from a replaced run leaves the new run running', () => {
            const first = startedRun('first');
            startedRun('second');

            send(first, { event: 'exit', data: 0 });

            expect(get(running)).toBe(true);
        });

        it('reports a command that couldn\'t be started', () => {
            const run = startedRun();

            send(run, { event: 'error', data: 'Failed to run \'test-program\': No such file or directory' });

            expect(get(errors).map(error => error.message)).toContain('Failed to run \'test-program\': No such file or directory');
            expect(get(running)).toBe(false);
        });
    });

    describe('a replaced run', () => {
        it('has its output ignored', () => {
            const first = startedRun('first');
            const second = startedRun('second');

            send(second, { event: 'stdout', data: ['new'] });
            send(first, { event: 'stdout', data: ['old'] });

            expect(get(stdout)).toEqual(['new']);
        });

        it('doesn\'t change the view when its reply to run_program comes late', async () => {
            let answerFirst: (value: undefined) => void = () => {};
            mockInvoke.mockImplementationOnce(() => new Promise((resolve) => {
                answerFirst = resolve;
            }));
            startedRun('first');
            startedRun('second');
            await vi.runAllTimersAsync();
            currentTrayView.set('errors');

            answerFirst(undefined);
            await vi.runAllTimersAsync();

            expect(get(currentTrayView)).toBe('errors');
        });
    });
});
