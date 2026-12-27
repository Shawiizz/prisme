import { palette, paletteVersion } from '../shared/palette';
import { showWaveformLook } from './theme';
import type { WaveformLook } from './models/backend';

const NONE = { low: null, mid: null, high: null };

function look(over: Partial<WaveformLook> = {}): WaveformLook {
  return { style: 'rekordbox', rekordbox: NONE, prisme: NONE, gridLines: 'medium', ...over };
}

describe('showWaveformLook', () => {
  afterEach(() => showWaveformLook(look()));

  it('shows the style and gives the colours the DJ chose over the theme’s', () => {
    showWaveformLook(
      look({
        style: 'prisme',
        rekordbox: { ...NONE, low: '#112233' },
        prisme: { ...NONE, high: '#445566' },
      }),
    );
    const root = document.documentElement;
    expect(root.dataset['waveStyle']).toBe('prisme');
    expect(root.style.getPropertyValue('--pr-wave-low')).toBe('#112233');
    expect(root.style.getPropertyValue('--pr-spectrum-high')).toBe('#445566');
    expect(root.style.getPropertyValue('--pr-wave-mid')).toBe('');
  });

  it('gives a colour back to the theme once it is none', () => {
    showWaveformLook(look({ rekordbox: { ...NONE, mid: '#abcdef' } }));
    expect(document.documentElement.style.getPropertyValue('--pr-wave-mid')).toBe('#abcdef');
    showWaveformLook(look());
    expect(document.documentElement.style.getPropertyValue('--pr-wave-mid')).toBe('');
  });

  it('has the palette read again, with the style and the width of the grid’s lines', () => {
    showWaveformLook(look());
    const before = palette();
    expect(before).toMatchObject({ style: 'rekordbox', gridLines: 'medium' });
    showWaveformLook(look({ style: 'prisme', gridLines: 'thick' }));
    expect(palette()).not.toBe(before);
    expect(palette()).toMatchObject({ style: 'prisme', gridLines: 'thick' });
  });

  it('leaves what is drawn alone while the look is the one already shown', () => {
    showWaveformLook(look({ style: 'prisme' }));
    const before = paletteVersion();
    showWaveformLook(look({ style: 'prisme' }));
    expect(paletteVersion()).toBe(before);
  });
});
