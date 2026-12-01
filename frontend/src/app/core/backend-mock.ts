import { Channel } from '@tauri-apps/api/core';
import { mockIPC } from '@tauri-apps/api/mocks';
import type { BackendError, Outcome } from './models/backend';

type Answer = (command: string, args: Record<string, unknown>) => unknown;

/** The backend mocked for a test by `answer`, as `mockIPC` mocks it: what a command sent in its
 * turn among the actions gives, or throws, is told back on the channel it was given (`reply`),
 * as the backend tells it. */
export function mockBackend(answer: Answer) {
  mockIPC(async (command, given) => {
    const args = (given ?? {}) as Record<string, unknown>;
    const reply = args['reply'];
    if (!(reply instanceof Channel)) return answer(command, args);
    const told = reply as Channel<Outcome<unknown>>;
    try {
      told.onmessage({ done: (await answer(command, args)) ?? null });
    } catch (failed) {
      told.onmessage({ failed: failed as BackendError });
    }
    return null;
  });
}
