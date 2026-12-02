import { Channel } from '@tauri-apps/api/core';
import type { Mock } from 'vitest';
import type { RunEvent } from '../../src/lib/stores/run';

/**
 * The channel the latest `run_program` call was given, so a test can send messages on it the
 * way the backend does. Needs the real `Channel` class (keep it when mocking
 * `@tauri-apps/api/core`) and `mockIPC`, which provides what its constructor needs.
 */
export function lastRunChannel(invoke: Mock): Channel<RunEvent> {
    const call = [...invoke.mock.calls].reverse().find(([command]) => command === 'run_program');
    const channel: unknown = call?.[1]?.onEvent;
    if (!(channel instanceof Channel)) throw new Error('run_program was not called with a channel');
    return channel;
}

/** Sends messages on a run's channel, as the backend does */
export function send(channel: Channel<RunEvent>, ...messages: RunEvent[]) {
    for (const message of messages) channel.onmessage(message);
}
