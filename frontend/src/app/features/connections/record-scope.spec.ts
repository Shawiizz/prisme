import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { RecordScope } from './record-scope';

describe('RecordScope', () => {
  afterEach(() => clearMocks());

  it('listens to the turntable shown, the one before let go, and to none once closed', async () => {
    const asked: [string, number][] = [];
    mockIPC((command, args) => void asked.push([command, (args as { deck: number }).deck]));
    const decks = (command: string) => asked.filter(([c]) => c === command).map(([, deck]) => deck);
    const scope = TestBed.createComponent(RecordScope);
    scope.componentRef.setInput('deck', 0);
    await scope.whenStable();
    expect(decks('subscribe_scope')).toEqual([0]);
    scope.componentRef.setInput('deck', 1);
    await scope.whenStable();
    expect(decks('unsubscribe_scope')).toEqual([0]);
    expect(decks('subscribe_scope')).toEqual([0, 1]);
    scope.destroy();
    expect(decks('unsubscribe_scope')).toEqual([0, 1]);
  });
});
