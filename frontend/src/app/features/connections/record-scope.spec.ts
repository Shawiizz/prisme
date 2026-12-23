import { TestBed } from '@angular/core/testing';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { RecordScope } from './record-scope';

const invoke = vi.hoisted(() => vi.fn(async (_command: string, _args?: unknown) => undefined));
vi.mock('@tauri-apps/api/core', () => ({
  invoke,
  Channel: class {
    onmessage: ((message: unknown) => void) | null = null;
  },
}));

const calls = (command: string) =>
  invoke.mock.calls
    .filter(([c]) => c === command)
    .map(([, args]) => (args as { deck: number }).deck);

describe('RecordScope', () => {
  beforeEach(() => invoke.mockClear());

  it('listens to the turntable shown, the one before let go, and to none once closed', async () => {
    const scope = TestBed.createComponent(RecordScope);
    scope.componentRef.setInput('deck', 0);
    await scope.whenStable();
    expect(calls('subscribe_scope')).toEqual([0]);
    scope.componentRef.setInput('deck', 1);
    await scope.whenStable();
    expect(calls('unsubscribe_scope')).toEqual([0]);
    expect(calls('subscribe_scope')).toEqual([0, 1]);
    scope.destroy();
    expect(calls('unsubscribe_scope')).toEqual([0, 1]);
  });
});
