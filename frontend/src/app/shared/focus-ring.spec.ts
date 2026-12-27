import { showFocusFromKeysOnly } from './focus-ring';

describe('showFocusFromKeysOnly', () => {
  const pointing = () => document.documentElement.classList.contains('pointing');
  const key = (type: string, name: string) =>
    document.dispatchEvent(new KeyboardEvent(type, { key: name }));
  let button: HTMLButtonElement;

  beforeEach(() => {
    button = document.body.appendChild(document.createElement('button'));
    showFocusFromKeysOnly();
  });
  afterEach(() => button.remove());

  it('leaves what was clicked without a ring as an arrow goes down the library', () => {
    button.focus();
    key('keydown', 'ArrowDown');
    key('keyup', 'ArrowDown');
    expect(pointing()).toBe(true);
  });

  it('shows the ring once a key moves the focus, until the next press', () => {
    key('keydown', 'Tab');
    button.focus();
    expect(pointing()).toBe(false);
    document.dispatchEvent(new Event('pointerdown'));
    expect(pointing()).toBe(true);
  });
});
