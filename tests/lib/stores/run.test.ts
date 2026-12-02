/**
 * @vitest-environment jsdom
 */
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { get } from 'svelte/store';

const mockInvoke = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({
    invoke: (...args: unknown[]) => mockInvoke(...args),
}));

import { stdout, running, exitCode, stdoutLock, query, stderr } from '../../../src/lib/stores/globals';
import { clearInput } from '../../../src/lib/stores/run';

describe('run.ts', () => {
    beforeEach(() => {
        vi.clearAllMocks();
        mockInvoke.mockResolvedValue(undefined);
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
});
